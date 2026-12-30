//! Videos with libmpv, opened at the first video rather than linked: where it is missing
//! EyeCanSee still starts and videos show an error. Linux: the system's libmpv, in every package
//! (decoders under patents, HEVC above all, stay out of ours); Windows: `libmpv-2.dll` next to
//! the exe. Frames come from mpv's software renderer (render API "sw"),
//! the same with any egui backend; mpv decodes (with the GPU when it can) and plays the sound.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{Color32, ColorImage};
use image::RgbaImage;

use crate::mpv_load::{Api, api};
pub use crate::mpv_load::{available, load_error, status};
pub(crate) use crate::mpv_stream::OpenFn;
pub use crate::mpv_stream::Reader;
pub use crate::mpv_player::{Chapter, Failure, Place, Player, wait_closed};
use crate::mpv_stream::{Stream, stream_open};

// From mpv's client.h and render.h (API 2.x).
pub(crate) const FORMAT_STRING: c_int = 1;
pub(crate) const FORMAT_FLAG: c_int = 3;
pub(crate) const FORMAT_INT64: c_int = 4;
pub(crate) const FORMAT_DOUBLE: c_int = 5;
pub(crate) const EVENT_SHUTDOWN: c_int = 1;
pub(crate) const EVENT_END_FILE: c_int = 7;
pub(crate) const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PLAYBACK_RESTART: c_int = 21;
/// `mpv_end_file_reason`: the file could not be played.
pub(crate) const END_FILE_REASON_ERROR: c_int = 4;
const PARAM_API_TYPE: c_int = 1;
const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
const PARAM_SW_SIZE: c_int = 17;
const PARAM_SW_FORMAT: c_int = 18;
const PARAM_SW_STRIDE: c_int = 19;
const PARAM_SW_POINTER: c_int = 20;
pub(crate) const UPDATE_FRAME: u64 = 1;

pub(crate) type Handle = *mut c_void;
pub(crate) type Render = *mut c_void;
type Update = Box<dyn Fn() + Send + Sync>;

#[repr(C)]
pub(crate) struct Param {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
pub(crate) struct Event {
    id: c_int,
    error: c_int,
    reply: u64,
    data: *mut c_void,
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|e| e.to_string())
}

unsafe extern "C" fn on_update(data: *mut c_void) {
    // SAFETY: `data` is the `Update` boxed in `Mpv`, freed only after the render context.
    unsafe { (*(data as *const Update))() }
}

/// What to play: a file mpv opens itself, or a `Reader`.
pub enum Input {
    File(PathBuf),
    Stream(Arc<dyn Reader>),
}

/// Every file is untrusted: a file named as a video can be a playlist that names web addresses
/// or other files (audit 4.6, #185). access-references=no: mpv expands no playlist and FFmpeg
/// opens nothing a file names (HLS segments, MOV references, ordered chapters, archives); the
/// file itself still opens, and EyeCanSee gives mpv only local paths and "eyecansee://" streams.
/// ytdl=no: no yt-dlp run on an address. load-scripts=no: no user scripts (libmpv already reads
/// no configuration). All in mpv's manual since 0.34 (the oldest we take, see `MIN_API`). Without
/// the first, mpv does not start (audit N07.1); a libmpv may be built without the other two.
const UNTRUSTED: &[(&str, &str)] = &[("access-references", "no"), ("ytdl", "no"), ("load-scripts", "no")];

/// An mpv core with its software renderer. `update` is called (from an mpv thread) when there is
/// a frame to draw: it must only wake someone up, never call mpv.
pub(crate) struct Mpv {
    api: &'static Api,
    handle: Handle,
    render: Render,
    _update: Box<Update>,
    /// The stream of a `Reader`, freed after the core (`Drop` first, then the fields).
    pub(crate) stream: Option<Arc<Stream>>,
}

// SAFETY: the client API is thread-safe; the render calls are made from one thread at a time
// (the player's thread, or the only thread of `still`).
unsafe impl Send for Mpv {}
// SAFETY: as for `Send`: the client API takes calls from any thread, the render calls stay on
// one thread at a time.
unsafe impl Sync for Mpv {}

impl Mpv {
    pub(crate) fn new(options: &[(&str, &str)], update: impl Fn() + Send + Sync + 'static) -> Result<Mpv, String> {
        Mpv::with(UNTRUSTED, options, update)
    }

    /// `new`, with the options against untrusted files given.
    fn with(untrusted: &[(&str, &str)], options: &[(&str, &str)], update: impl Fn() + Send + Sync + 'static) -> Result<Mpv, String> {
        let api = api()?;
        // SAFETY: calls as documented in client.h and render.h; `Drop` frees what was created.
        unsafe {
            let handle = (api.create)();
            if handle.is_null() {
                return Err(not_started("mpv_create"));
            }
            let mut mpv = Mpv { api, handle, render: std::ptr::null_mut(), _update: Box::new(Box::new(update)), stream: None };
            // libmpv reads no configuration files and takes no keys unless asked.
            // video-rotate=no: the software renderer crops with the rotated rectangle but scales the
            // unrotated frame (libmpv_sw.c, mpv 0.41): a phone's portrait video (rotation 90 in
            // the file) aborted on an assertion. The rotation is applied by us: see `rotation`.
            for (k, v) in [("vo", "libmpv"), ("terminal", "no"), ("video-rotate", "no")].iter().chain(options) {
                (api.set_option_string)(handle, cstr(k)?.as_ptr(), cstr(v)?.as_ptr());
            }
            // Last, so that no option of ours takes them back.
            for (i, (k, v)) in untrusted.iter().enumerate() {
                let r = (api.set_option_string)(handle, cstr(k)?.as_ptr(), cstr(v)?.as_ptr());
                if r < 0 && i == 0 {
                    return Err(not_started(&format!("the option {k}={v} (error {r})")));
                } else if r < 0 {
                    log!("mpv: no option {k}={v} (error {r})");
                }
            }
            if (api.initialize)(handle) < 0 {
                return Err(not_started("mpv_initialize"));
            }
            let mut params = [Param { kind: PARAM_API_TYPE, data: c"sw".as_ptr() as *mut c_void }, Param { kind: 0, data: std::ptr::null_mut() }];
            if (api.render_create)(&mut mpv.render, handle, params.as_mut_ptr()) < 0 {
                return Err(not_started("mpv_render_context_create"));
            }
            let data = &*mpv._update as *const Update as *mut c_void;
            (api.render_set_update_callback)(mpv.render, Some(on_update), data);
            Ok(mpv)
        }
    }

    /// Starts loading `input`; a stream through the protocol "eyecansee://".
    pub(crate) fn load(&mut self, input: Input) -> Result<(), String> {
        let url = match input {
            Input::File(path) => path.to_string_lossy().into_owned(),
            Input::Stream(reader) => {
                let stream = self.stream.insert(Arc::new(Stream::new(reader)));
                let user = Arc::as_ptr(stream) as *mut c_void;
                // SAFETY: `user` lives as long as the core, `stream_open` matches `OpenFn`.
                let r = unsafe { (self.api.stream_cb_add_ro)(self.handle, c"eyecansee".as_ptr(), user, stream_open) };
                if r < 0 {
                    return Err(not_loaded(format!("mpv_stream_cb_add_ro: error {r}")));
                }
                "eyecansee://video".into()
            }
        };
        self.command(&["loadfile", &url]).map_err(not_loaded)
    }

    pub(crate) fn command(&self, args: &[&str]) -> Result<(), String> {
        self.run(args, false)
    }

    /// Several commands as one, written as in input.conf with `;` between them: mpv runs them all
    /// with no turn of its play loop in between. Unlike `command`, a command written this way puts
    /// its message on the picture unless it starts with `no-osd` (client.h).
    pub(crate) fn command_list(&self, commands: &str) -> Result<(), String> {
        let c = cstr(commands)?;
        // SAFETY: a C string that outlives the call.
        let r = unsafe { (self.api.command_string)(self.handle, c.as_ptr()) };
        if r < 0 { Err(format!("mpv {commands}: error {r}")) } else { Ok(()) }
    }

    /// As `command`, without waiting for mpv to run it (mpv may be busy: a slow phone, #276).
    pub(crate) fn command_async(&self, args: &[&str]) -> Result<(), String> {
        self.run(args, true)
    }

    fn run(&self, args: &[&str], no_wait: bool) -> Result<(), String> {
        let args = args.iter().map(|a| cstr(a)).collect::<Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: a NULL-terminated array of strings that outlive the call (mpv copies them for
        // an asynchronous one).
        let r = unsafe { if no_wait { (self.api.command_async)(self.handle, 0, ptrs.as_ptr()) } else { (self.api.command)(self.handle, ptrs.as_ptr()) } };
        if r < 0 { Err(format!("mpv {}: error {r}", args[0].to_string_lossy())) } else { Ok(()) }
    }

    /// The thread waiting for mpv's next event gets it at once (`mpv_wakeup`).
    pub(crate) fn wake(&self) {
        // SAFETY: thread-safe, as the whole client API.
        unsafe { (self.api.wakeup)(self.handle) }
    }

    pub(crate) fn property<T: Default>(&self, name: &str, format: c_int) -> Option<T> {
        let name = cstr(name).ok()?;
        let mut value = T::default();
        // SAFETY: `T` matches `format` at every call (f64 for DOUBLE, i64 for INT64, c_int for FLAG).
        let r = unsafe { (self.api.get_property)(self.handle, name.as_ptr(), format, &mut value as *mut T as *mut c_void) };
        (r >= 0).then_some(value)
    }

    pub(crate) fn string(&self, name: &str) -> Option<String> {
        let mut value: *mut c_char = std::ptr::null_mut();
        let name = cstr(name).ok()?;
        // SAFETY: STRING gives a C string owned by mpv, copied and then freed with mpv_free.
        unsafe {
            if (self.api.get_property)(self.handle, name.as_ptr(), FORMAT_STRING, &mut value as *mut *mut c_char as *mut c_void) < 0 || value.is_null() {
                return None;
            }
            let s = std::ffi::CStr::from_ptr(value).to_string_lossy().into_owned();
            (self.api.free)(value as *mut c_void);
            Some(s)
        }
    }

    fn wait(&self, timeout: f64) -> c_int {
        self.next_event(timeout).0
    }

    /// The next event's id and, for `END_FILE`, its reason and mpv's error (`mpv_event_end_file`,
    /// whose first two fields are the same in every API we take).
    pub(crate) fn next_event(&self, timeout: f64) -> (c_int, Option<(c_int, c_int)>) {
        // SAFETY: the event and its data stay valid until the next call; read here only.
        unsafe {
            let event = &*(self.api.wait_event)(self.handle, timeout);
            let end = (event.id == EVENT_END_FILE && !event.data.is_null()).then(|| {
                let data = event.data as *const c_int;
                (*data, *data.add(1))
            });
            (event.id, end)
        }
    }

    pub(crate) fn update(&self) -> u64 {
        // SAFETY: see `Send` above.
        unsafe { (self.api.render_update)(self.render) }
    }

    /// Degrees clockwise the file asks to turn its frames by (0, 90, 180, 270), ignored by
    /// mpv because of video-rotate=no.
    pub(crate) fn rotation(&self) -> i64 {
        self.property::<i64>("current-tracks/video/demux-rotation", FORMAT_INT64).unwrap_or(0).rem_euclid(360)
    }

    /// Size of the video as shown (aspect ratio applied, rotation not: see `rotation`).
    pub(crate) fn size(&self) -> Option<[u32; 2]> {
        let w = self.property::<i64>("dwidth", FORMAT_INT64)?;
        let h = self.property::<i64>("dheight", FORMAT_INT64)?;
        (w > 0 && h > 0).then_some([w as u32, h as u32])
    }

    /// The current frame scaled to `size`, opaque RGBA. `wait`: until the frame's time comes. Smaller
    /// beyond `DRAWN_MOST` pixels: the size shown (`size`) is the video's own times the proportions of
    /// its pixels, which its file says as large as it likes (audit 0.80.0, N08.1).
    pub(crate) fn draw(&self, size: [u32; 2], wait: bool) -> RgbaImage {
        let size @ [w, h] = within(size, DRAWN_MOST);
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        self.draw_into(size, wait, &mut pixels);
        RgbaImage::from_raw(w, h, pixels).expect("w × h × 4 bytes")
    }

    /// As `draw`, straight into the pixels of a texture: no conversion left for the window
    /// (opaque, so premultiplied or not is the same).
    pub(crate) fn draw_frame(&self, size: [u32; 2], wait: bool) -> ColorImage {
        let [w, h] = size;
        let mut pixels = zeroed_pixels(w as usize * h as usize);
        // SAFETY: Color32 is four u8 in the order r, g, b, a (repr(C)).
        let bytes = unsafe { std::slice::from_raw_parts_mut(pixels.as_mut_ptr() as *mut u8, pixels.len() * 4) };
        self.draw_into(size, wait, bytes);
        ColorImage::new([w as usize, h as usize], pixels)
    }

    // ponytail: stride w×4, not aligned to 64 as mpv prefers; align it if rendering turns out slow
    fn draw_into(&self, size: [u32; 2], wait: bool, pixels: &mut [u8]) {
        let [w, h] = size;
        let mut dims = [w as c_int, h as c_int];
        let mut stride = w as usize * 4;
        let mut block = c_int::from(wait);
        let mut params = [
            Param { kind: PARAM_SW_SIZE, data: dims.as_mut_ptr() as *mut c_void },
            Param { kind: PARAM_SW_FORMAT, data: c"rgb0".as_ptr() as *mut c_void },
            Param { kind: PARAM_SW_STRIDE, data: &mut stride as *mut usize as *mut c_void },
            Param { kind: PARAM_SW_POINTER, data: pixels.as_mut_ptr() as *mut c_void },
            Param { kind: PARAM_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut c_int as *mut c_void },
            Param { kind: 0, data: std::ptr::null_mut() },
        ];
        // SAFETY: `pixels` holds stride × h bytes, the parameters outlive the call.
        unsafe { (self.api.render)(self.render, params.as_mut_ptr()) };
        // "rgb0": the fourth byte is undefined.
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    }
}

/// `n` pixels to draw into, from memory the system gives already zeroed: no pass to fill them
/// first, which mpv overwrites (2 ms a 4K frame, 0.4 ms at 2560x1440 on a desktop PC, #17).
fn zeroed_pixels(n: usize) -> Vec<Color32> {
    if n == 0 {
        return Vec::new();
    }
    let layout = std::alloc::Layout::array::<Color32>(n).expect("frame size");
    // SAFETY: zeroed bytes are a valid Color32 (four u8); the Vec gets the pointer with the length
    // and capacity of the layout it was allocated with, so it frees it with the same layout.
    unsafe {
        let ptr = std::alloc::alloc_zeroed(layout) as *mut Color32;
        if ptr.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Vec::from_raw_parts(ptr, n, n)
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        #[cfg(test)]
        tests::DESTROYED.set(tests::DESTROYED.get() + 1);
        let this = &*self;
        let end = move || {
            // SAFETY: the render context goes before the core (render.h), each freed once.
            unsafe {
                if !this.render.is_null() {
                    (this.api.render_free)(this.render);
                }
                (this.api.terminate_destroy)(this.handle);
            }
            if let Some(stream) = &this.stream {
                stream.let_closed_go();
            }
        };
        // On Windows, on a thread of its own. The last handle destroys mpv's core on the thread
        // that frees it, audio output included, and WASAPI's `uninit` (ao_wasapi.c) calls
        // `CoUninitialize` there, though its `CoInitializeEx` was on mpv's own thread. On the
        // window's thread each video with sound closed undid one of the window's own COM
        // initializations: after two or three, the taskbar object winit keeps for full screen was
        // gone, and the next F11 or slideshow crashed in `MarkFullscreenWindow` (access
        // violation; seen on Windows 11, 2026-11-18: F11 twice, a video opened and closed three
        // times, F11).
        if cfg!(windows) {
            std::thread::scope(|s| {
                s.spawn(end);
            });
        } else {
            end();
        }
    }
}

/// The most pixels of a frame drawn (`Mpv::draw`), 512 MB: more than a video of 16K has (15360 × 8640).
/// Fewer in the tests, which ask for more on purpose.
const DRAWN_MOST: u64 = if cfg!(test) { 1 << 24 } else { 1 << 27 };

/// `size` reduced to at most `most` pixels, its proportions kept as far as they can.
fn within([w, h]: [u32; 2], most: u64) -> [u32; 2] {
    let pixels = u64::from(w) * u64::from(h);
    if pixels <= most {
        return [w, h];
    }
    let scale = (most as f64 / pixels as f64).sqrt();
    let h = ((f64::from(h) * scale) as u64).clamp(1, most);
    let w = ((f64::from(w) * scale) as u64).clamp(1, most / h);
    [w as u32, h as u32]
}

/// `size` reduced to fit in a `side` × `side` square (0: unchanged), at least 1 × 1.
pub fn fit(size: [u32; 2], side: u32) -> [u32; 2] {
    let [w, h] = size;
    if side == 0 || (w <= side && h <= side) {
        return size;
    }
    let scale = side as f64 / w.max(h) as f64;
    [((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1)]
}

/// A wake-up flag shared with mpv's update callback.
#[derive(Default)]
struct Signal {
    set: Mutex<bool>,
    cv: Condvar,
}

impl Signal {
    fn raise(&self) {
        *self.set.lock().unwrap() = true;
        self.cv.notify_all();
    }

    /// False if `timeout` passed without a signal.
    fn wait(&self, timeout: Duration) -> bool {
        let set = self.set.lock().unwrap();
        let (mut set, r) = self.cv.wait_timeout_while(set, timeout, |s| !*s).unwrap();
        *set = false;
        !r.timed_out()
    }
}

/// The error of `Mpv::new` when libmpv does not start; `call`, the function that failed, goes to
/// the log. A Fluent id of `fault::TOLD`, said in the user's language where it is shown (audit
/// 4.16, ME, Q30).
pub(crate) fn not_started(call: &str) -> String {
    log!("mpv: {call} failed");
    NOT_STARTED.into()
}

/// The error of `Mpv::load` when libmpv does not take the file; `detail`, the call and its code,
/// goes to the log. As `not_started`.
pub(crate) fn not_loaded(detail: String) -> String {
    log!("mpv: {detail}");
    NOT_LOADED.into()
}

/// The error of `not_started`.
pub const NOT_STARTED: &str = "video-engine-not-started";

/// The error of `not_loaded`.
pub const NOT_LOADED: &str = "video-engine-not-loaded";

/// The error of a still (a video's thumbnail) when mpv cannot play the file at all: the
/// slideshow takes it as a video that does not open (#209). Like the two below, a Fluent id of
/// `fault::TOLD`: kept as it is, said in the user's language where it is shown (audit 4.16).
pub const CANNOT_PLAY: &str = "video-cannot-play";

/// The error of a still when no frame came in time (a slow phone or server, a stuck decoder).
pub const STILL_TIMEOUT: &str = "video-still-timeout";

/// The error of a still when mpv opened the file but it has no picture to draw.
pub const NO_PICTURE: &str = "video-no-picture";

/// The error of `info` when the file's details did not come in time. Like the one below, a
/// Fluent id of `fault::TOLD`, said in the user's language in the metadata panel (audit 4.16).
pub const INFO_TIMEOUT: &str = "video-info-timeout";

/// The error of `info` when mpv cannot open the file.
pub const CANNOT_OPEN: &str = "video-cannot-open";

/// One frame of the video, at most `side` on the longer side. For a thumbnail, at a tenth of the
/// video (the first ones are often black). `side` 0, the slideshow: at full size, within the
/// largest texture as a photo (`decode::MAX_SIDE`), and the first frame, the one the video starts
/// playing from (at a tenth, the picture jumped as the video began: Piero, 2026-11-18).
pub fn still(input: Input, side: u32) -> Result<RgbaImage, String> {
    still_with(input, side, &[])
}

/// `still` with more mpv options, set after its own (the later wins).
pub(crate) fn still_with(input: Input, side: u32, more: &[(&str, &str)]) -> Result<RgbaImage, String> {
    let signal = Arc::new(Signal::default());
    let s = signal.clone();
    // One decoding thread: stills are made many at a time, one per core. A small read buffer:
    // opening a fragmented MP4 (dashcam) reads every fragment header, each with a whole buffer
    // (26 MB read with the default 128k, 8.7 MB with 4k, same frame). autoload-files=no: the
    // folder is not listed for subtitles, audio and covers beside the video.
    let start = if side == 0 { "0%" } else { "10%" };
    let options = [("pause", "yes"), ("start", start), ("aid", "no"), ("sid", "no"), ("hwdec", "no"), ("vd-lavc-threads", "1"), ("stream-buffer-size", "4k"), ("autoload-files", "no")];
    let options: Vec<_> = options.iter().chain(more).copied().collect();
    let mut mpv = Mpv::new(&options, move || s.raise())?;
    mpv.load(input)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let left = || deadline.saturating_duration_since(Instant::now());
    loop {
        if left().is_zero() {
            return Err(STILL_TIMEOUT.into());
        }
        match mpv.wait(left().as_secs_f64()) {
            EVENT_PLAYBACK_RESTART => break,
            EVENT_END_FILE | EVENT_SHUTDOWN => return Err(CANNOT_PLAY.into()),
            _ => {}
        }
    }
    // The seek is done; the frame reaches the renderer shortly after.
    while mpv.update() & UPDATE_FRAME == 0 {
        if !signal.wait(left()) {
            return Err(STILL_TIMEOUT.into());
        }
    }
    let size = mpv.size().ok_or(NO_PICTURE)?;
    // It becomes a texture: within the largest side of one, past which the program ends (R22.1).
    let img = mpv.draw(fit(size, if side == 0 { crate::decode::MAX_SIDE } else { side }), false);
    Ok(match mpv.rotation() {
        90 => image::imageops::rotate90(&img),
        180 => image::imageops::rotate180(&img),
        270 => image::imageops::rotate270(&img),
        _ => img,
    })
}

/// What the file says about itself (container and tracks), read without decoding but for a size
/// the tracks do not say (`decoded_size`).
#[derive(Debug, Default)]
pub struct Info {
    /// Container tags found among `TAGS` (key as written there, value).
    pub tags: Vec<(&'static str, String)>,
    pub duration: Option<f64>,
    /// First video track: codec name ("hevc"), stored size ([0, 0] when the file does not say it and
    /// no frame was decoded: `decoded_size`), rotation in degrees, frames a second.
    pub video: Option<(String, [i64; 2], i64, Option<f64>)>,
    /// First audio track: codec name, sample rate, channels.
    pub audio: Option<(String, Option<i64>, Option<i64>)>,
}

/// Container tags shown in the metadata panel: phones (Android, iPhone), cameras, drones.
pub const TAGS: &[&str] = &[
    "creation_time",
    "location",
    "com.apple.quicktime.location.ISO6709",
    "speed_average_kmh",
    "speed_top_kmh",
    "date_recorded",
    "com.apple.quicktime.make",
    "com.apple.quicktime.model",
    "com.apple.quicktime.software",
    "com.android.manufacturer",
    "com.android.model",
    "com.android.version",
    "make",
    "model",
    "encoder",
];

/// The tags and tracks of a video; no frame is decoded, but for a size they do not say
/// (`decoded_size`).
pub fn info(input: Input) -> Result<Info, String> {
    // Silent, not without audio: an audio file with "aid=no" has nothing to open (2026-10-30).
    // autoload-files=no: as in `still`.
    let options = [("pause", "yes"), ("ao", "null"), ("sid", "no"), ("stream-buffer-size", "4k"), ("autoload-files", "no")];
    let mut mpv = Mpv::new(&options, || {})?;
    mpv.load(input)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(INFO_TIMEOUT.into());
        }
        match mpv.wait(left.as_secs_f64()) {
            EVENT_FILE_LOADED => break,
            EVENT_END_FILE | EVENT_SHUTDOWN => return Err(CANNOT_OPEN.into()),
            _ => {}
        }
    }
    let mut info = Info { duration: mpv.property("duration", FORMAT_DOUBLE), ..Info::default() };
    for &key in TAGS {
        if let Some(v) = mpv.string(&format!("metadata/by-key/{key}")).filter(|v| !v.trim().is_empty()) {
            info.tags.push((key, v.trim().to_string()));
        }
    }
    for i in 0..mpv.property::<i64>("track-list/count", FORMAT_INT64).unwrap_or(0) {
        let t = |k: &str| format!("track-list/{i}/{k}");
        let codec = mpv.string(&t("codec")).unwrap_or_default();
        match mpv.string(&t("type")).as_deref() {
            Some("video") if info.video.is_none() && mpv.property::<c_int>(&t("image"), FORMAT_FLAG) != Some(1) => {
                let mut size = [mpv.property(&t("demux-w"), FORMAT_INT64).unwrap_or(0), mpv.property(&t("demux-h"), FORMAT_INT64).unwrap_or(0)];
                if size.contains(&0) {
                    size = decoded_size(&mpv, deadline);
                }
                let rotation = mpv.property(&t("demux-rotation"), FORMAT_INT64).unwrap_or(0);
                info.video = Some((codec, size, rotation, mpv.property(&t("demux-fps"), FORMAT_DOUBLE)));
            }
            Some("audio") if info.audio.is_none() => {
                info.audio = Some((codec, mpv.property(&t("demux-samplerate"), FORMAT_INT64), mpv.property(&t("demux-channel-count"), FORMAT_INT64)));
            }
            _ => {}
        }
    }
    Ok(info)
}

/// The stored size of the video playing, from its first frame decoded: of a file whose tracks
/// do not say it. MPEG-4 Part 2 and H.263 in MP4, MOV and 3GP: FFmpeg leaves their size to the
/// decoder (`mov.c`), and a 1920 × 1080 video was "0 × 0" under its thumbnail and among its
/// metadata (Piero, 24/12). [0, 0] when no frame comes by `deadline`: no size is shown then.
fn decoded_size(mpv: &Mpv, deadline: Instant) -> [i64; 2] {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match mpv.wait(left.as_secs_f64()) {
            EVENT_PLAYBACK_RESTART => break,
            EVENT_END_FILE | EVENT_SHUTDOWN => return [0, 0],
            _ if left.is_zero() => return [0, 0],
            _ => {}
        }
    }
    let side = |side: &str| mpv.property(&format!("video-params/{side}"), FORMAT_INT64).unwrap_or(0);
    [side("w"), side("h")]
}

/// "m:ss" or "h:mm:ss".
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    thread_local! {
        /// The mpv cores destroyed on this thread (`Drop for Mpv`).
        pub(crate) static DESTROYED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    /// A file read through `Reader`, as a phone would be.
    struct Bytes(Vec<u8>);

    impl Reader for Bytes {
        fn size(&self) -> u64 {
            self.0.len() as u64
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            Ok(self.0[offset as usize..(offset + len) as usize].to_vec())
        }
    }

    struct Slow(Bytes, bool);

    /// The bytes of `Bytes`, as from a phone or a server, each read given by the test (`steps`): the
    /// start is given at once, and `asked` is where the last read held begins.
    struct Paced {
        bytes: Bytes,
        steps: crate::test_wait::Steps,
        asked: std::sync::atomic::AtomicU64,
    }

    impl Reader for Paced {
        fn size(&self) -> u64 {
            self.bytes.size()
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            if offset > 0 {
                self.asked.store(offset, std::sync::atomic::Ordering::SeqCst);
                self.steps.take_blocking();
            }
            self.bytes.read(offset, len)
        }
    }

    /// Every read still held given, however the test ends: the player waits for them to close.
    struct Opened(Arc<Paced>);

    impl Drop for Opened {
        fn drop(&mut self) {
            self.0.steps.open();
        }
    }

    /// The bytes of `Bytes`, failing from `from` on, as a phone unplugged while it plays.
    struct Failing(Bytes, u64);

    impl Reader for Failing {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            if offset + len > self.1 { Err("error-device-gone\u{1}USB 3-2".into()) } else { self.0.read(offset, len) }
        }
    }

    /// `n` bytes that look random, always the same.
    pub(crate) fn noise(n: usize) -> Vec<u8> {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as u8
            })
            .collect()
    }

    /// A real MP4 with its index at the start (`moov` before `mdat`): its boxes up to the data
    /// kept, the data replaced with noise. Its length and size are read, no frame decodes.
    pub(crate) fn header_and_noise() -> Vec<u8> {
        let mut v = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let mut at = 0;
        while let Some((kind, size)) = crate::mp4::box_header(&v[at..]) {
            if &kind == b"mdat" {
                break;
            }
            at += size as usize;
        }
        let keep = at + 16;
        let len = v.len();
        v.truncate(keep);
        v.extend(noise(len - keep));
        v
    }

    /// Half a second of silence, as a WAV: a file with sound and no picture.
    fn silence() -> Vec<u8> {
        let (rate, data) = (8000u32, 4000u32);
        let mut v = b"RIFF".to_vec();
        v.extend((36 + data).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes()); // PCM
        v.extend(1u16.to_le_bytes()); // mono
        v.extend(rate.to_le_bytes());
        v.extend(rate.to_le_bytes()); // bytes a second, 8 bits
        v.extend(1u16.to_le_bytes());
        v.extend(8u16.to_le_bytes());
        v.extend(b"data");
        v.extend(data.to_le_bytes());
        v.extend(std::iter::repeat_n(128u8, data as usize));
        v
    }

    /// Whether mpv finds a sound output here, for the tests that need one: `silence` played by a
    /// bare mpv, not by the `Player` those tests try. Only mpv's own "no output opened" is a no;
    /// anything else that goes wrong is left to the test to find.
    pub(crate) fn sound_output() -> bool {
        const AO_INIT_FAILED: c_int = -14; // client.h, MPV_ERROR_AO_INIT_FAILED
        let mut mpv = Mpv::new(&[("volume", "0"), ("mute", "yes"), ("audio-client-name", "EyeCanSee")], || {}).unwrap();
        mpv.load(stream(silence())).unwrap();
        let wait = crate::test_wait::Wait::new();
        while !wait.over() {
            if let (EVENT_END_FILE, Some((_, error))) = mpv.next_event(0.1) {
                return error != AO_INIT_FAILED;
            }
        }
        true
    }

    /// What mpv says of `player`, to tell why a wait went wrong.
    fn mpv_state(player: &Player) -> String {
        let said = |p: &str| player.mpv.string(p).unwrap_or_else(|| "-".into());
        let names = ["time-pos", "duration", "eof-reached", "pause", "idle-active", "current-ao", "current-tracks/video/id", "current-tracks/audio/id", "vo-configured"];
        names.map(|p| format!("{p} {}", said(p))).join(", ")
    }

    /// What `Player::error` says once mpv has settled on the file, as long as that takes: it
    /// did not load it (`error` says so), or it played it to its end with its tracks chosen
    /// (`start_tracks`; before them mpv is at an end too, with nothing to play). A damaged video
    /// is run through to its end: 0.4 s alone, 5 to 13 s with the whole suite and more tests at
    /// once (24/11/2026), where a wait of 10 s failed. mpv dropping a file it had loaded is an
    /// error of its own (`Failure::NoSound`, #327).
    fn settled(player: &Player) -> Option<Failure> {
        let id = |p: &str| player.mpv.property::<i64>(p, FORMAT_INT64);
        let wait = crate::test_wait::Wait::new();
        loop {
            wait.check(|| format!("mpv settled on the file: {}", mpv_state(player)));
            if let Some(e) = player.error() {
                return Some(e);
            }
            let chosen = id("current-tracks/video/id").is_some() || id("current-tracks/audio/id").is_some();
            if chosen && player.ended() {
                return player.error();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn stream(bytes: Vec<u8>) -> Input {
        Input::Stream(Arc::new(Bytes(bytes)))
    }

    /// A good video through a stream (a phone, a server, a motion photo): it plays, and after a
    /// jump to the middle it goes on playing from there, without an error. mpv lets a stream go
    /// (`cancel_fn`, #276) only when it closes, and the tracks turned on after the rotation
    /// (#173) keep it. Skipped without libmpv (the Windows CI).
    #[test]
    fn stream_plays_and_jumps() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let player = Player::open(stream(good), 0, true, || {}).unwrap();
        // Six frames drawn past `from`, however long they take. A test held up while the video ran
        // to its end goes back to `from` for the rest of them.
        let plays = |from: f64, what: &str| {
            let (wait, mut n) = (crate::test_wait::Wait::within(60), 0);
            while n < 6 {
                wait.check(|| format!("{what}: {n} frames, {}", mpv_state(&player)));
                assert_eq!(player.error(), None, "{what}: {}", mpv_state(&player));
                if let Some(size) = player.video_size() {
                    player.set_size(fit(size, 200));
                }
                n += usize::from(player.frame().is_some() && !player.seeking() && player.position() > from);
                if player.ended() {
                    player.seek(from, true);
                    player.play();
                    wait.until("back from its end", || !player.ended());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        plays(0.0, "from its start");
        player.seek(5.0, true);
        plays(5.0, "after the jump");
    }

    /// Audit N07.1: an mpv that does not take the option keeping it from what a file names does not
    /// start, with the error of an engine that does not; one without what the others switch off (a
    /// libmpv with no scripts) does. The option refused is a made-up name.
    #[test]
    fn a_defence_refused_starts_no_mpv() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let start = |untrusted: &[(&str, &str)]| Mpv::with(untrusted, &[("ao", "null")], || {}).map(drop);
        assert_eq!(start(UNTRUSTED), Ok(()));
        assert_eq!(start(&[UNTRUSTED[0], ("made-up-option", "no")]), Ok(()), "one that may be missing");
        assert_eq!(start(&[("made-up-option", "no"), UNTRUSTED[1]]), Err(NOT_STARTED.into()));
    }

    /// #209: a file mpv cannot play says why instead of a spinner forever: one it does not
    /// recognise (noise, as a file and as a stream), one that opens but has no frame that decodes,
    /// one whose stream fails (its own error); a file with sound only is not an error. Skipped
    /// without libmpv (the Windows CI). Without a sound output (`Player::open_silent`): on a
    /// computer with none it failed (Windows 11, 9/12).
    #[test]
    fn broken_videos_say_why() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let open = |input| Player::open_silent(input).unwrap();
        let dir = std::env::temp_dir().join(format!("eyecansee-209-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("broken.mp4");
        std::fs::write(&file, noise(20_000)).unwrap();
        let found = [
            ("noise, file", settled(&open(Input::File(file)))),
            ("noise, stream", settled(&open(stream(noise(20_000))))),
            ("header and noise", settled(&open(stream(header_and_noise())))),
        ];
        let _ = std::fs::remove_dir_all(&dir);
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let cut = open(Input::Stream(Arc::new(Failing(Bytes(good), 10_000))));
        let read = settled(&cut);
        let audio = open(stream(silence()));
        let sound = settled(&audio);
        println!("{found:?}, read {read:?}, sound {sound:?}");
        assert_eq!(found.clone().map(|f| f.1), [Some(Failure::NotVideo), Some(Failure::NotVideo), Some(Failure::NoPicture)], "{found:?}");
        assert_eq!(read, Some(Failure::Read("error-device-gone\u{1}USB 3-2".into())));
        let played = audio.ended() && audio.mpv.property::<i64>("current-tracks/audio/id", FORMAT_INT64).is_some();
        assert!(sound.is_none() && played, "sound only: {sound:?}, {}", mpv_state(&audio));
    }

    /// Audit V.2 (27/11): a video whose picture mpv has no decoder for (a codec this libmpv does
    /// not know; here a Matroska track with a made-up codec). Without sound mpv dropped it, and
    /// the viewer said that no sound output could be opened (#327's message); with sound, the
    /// sound played under a spinner to its end, and nothing was said. Neither is a sound output
    /// that does not open, and both say so. Skipped without libmpv (the Windows CI) or ffmpeg.
    #[test]
    fn a_picture_without_a_decoder_says_so() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264", "libopus"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-v2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let made = |name: &str, sound: bool| -> Option<Vec<u8>> {
            let file = dir.join(name);
            let mut args = vec!["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=1:s=160x120:r=10"];
            args.extend(if sound { ["-f", "lavfi", "-i", "sine=d=1", "-c:a", "libopus"].as_slice() } else { ["-an"].as_slice() });
            args.extend(["-c:v", "libx264"]);
            let ok = std::process::Command::new("ffmpeg").args(&args).arg(&file).status().ok()?.success();
            let mut bytes = std::fs::read(&file).ok().filter(|_| ok)?;
            let at = bytes.windows(15).position(|w| w == b"V_MPEG4/ISO/AVC")?;
            bytes[at..at + 15].copy_from_slice(b"V_EYECANSEE/XYZ");
            Some(bytes)
        };
        let (silent, sound) = (made("silent.mkv", false), made("sound.mkv", true));
        let _ = std::fs::remove_dir_all(&dir);
        let (silent, sound) = (silent.expect("ffmpeg made no video"), sound.expect("ffmpeg made no video"));
        let open = |input| Player::open(input, 0, true, || {}).unwrap();
        let (silent, sound) = (open(stream(silent)), open(stream(sound)));
        let said = (settled(&silent), settled(&sound));
        println!("{said:?}\nsilent: {}\nsound: {}", mpv_state(&silent), mpv_state(&sound));
        assert!(said.0.is_some() && said.0 != Some(Failure::NoSound), "without sound: {:?}", said.0);
        assert!(said.1.is_some() && said.1 != Some(Failure::NoSound), "with sound: {:?}", said.1);
    }

    /// Piero, 24/12: an MPEG-4 (Part 2) video in an MP4, 1920 × 1080, was "0 × 0" under its
    /// thumbnail and among its metadata. FFmpeg leaves the size of MPEG-4 Part 2 and H.263 in MP4,
    /// MOV and 3GP to the decoder, and `info` decoded nothing: the first frame says it. Small
    /// made-up videos, from a file and as a phone gives them; skipped without libmpv or an ffmpeg
    /// with those encoders.
    #[test]
    fn the_size_of_a_video_whose_tracks_do_not_say_it() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "h263"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-size0-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sizes = |name: &str, size: &str, codec: &str| {
            let (file, source) = (dir.join(name), format!("testsrc=d=0.4:s={size}:r=10"));
            let made = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", &source, "-an", "-c:v", codec]).arg(&file).status();
            assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no {name}");
            let size = |input| info(input).unwrap().video.map(|(codec, size, ..)| (codec, size));
            (size(stream(std::fs::read(&file).unwrap())), size(Input::File(file)))
        };
        let found = [sizes("a.mp4", "64x32", "mpeg4"), sizes("b.mov", "64x32", "mpeg4"), sizes("c.3gp", "176x144", "h263")];
        let _ = std::fs::remove_dir_all(&dir);
        let same = |codec: &str, size| (Some((codec.to_string(), size)), Some((codec.to_string(), size)));
        assert_eq!(found, [same("mpeg4", [64, 32]), same("mpeg4", [64, 32]), same("h263", [176, 144])]);
    }

    /// N08.1: a size within the limit is left as it is, another reduced, its proportions kept until a
    /// side is one pixel.
    #[test]
    fn n08_1_sizes_within_a_limit() {
        let most = 1 << 27;
        assert_eq!(super::within([15360, 8640], most), [15360, 8640]);
        assert_eq!(super::within([32768, 16384], most), [16384, 8192]);
        for size in [[u32::MAX, u32::MAX], [i32::MAX as u32, 1], [1, i32::MAX as u32], [1_920_000, 1080]] {
            let [w, h] = super::within(size, most);
            assert!(w > 0 && h > 0 && u64::from(w) * u64::from(h) <= most, "{size:?}: {w} × {h}");
        }
    }

    /// Audit 0.80.0, N08.1: a video of 64 × 36 pixels that says each is 20,000 times wider than tall is
    /// shown by mpv as 1,280,000 × 36: its still at full size (the slideshow) and the frame copied
    /// or saved are drawn within `DRAWN_MOST`, not 4 bytes for each of those pixels. A made-up
    /// video; skipped without libmpv or ffmpeg.
    #[test]
    fn n08_1_frames_of_very_wide_pixels_within_a_limit() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mjpeg"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-n081-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // In NUT: FFmpeg 4.4 (Ubuntu, GitHub) leaves the shape of the pixels out of a MOV, and mpv does
        // not find that of a Matroska file made by FFmpeg 9.
        let file = dir.join("wide.nut");
        let args = ["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=1:s=64x36:r=10", "-vf", "setsar=r=20000/1:max=100000", "-an", "-c:v", "mjpeg"];
        assert!(std::process::Command::new("ffmpeg").args(args).arg(&file).status().is_ok_and(|s| s.success()), "ffmpeg made no video");
        let player = Player::open(Input::File(file.clone()), 0, true, || {}).unwrap();
        let said = player_size(&player);
        let (tx, rx) = std::sync::mpsc::channel();
        player.grab(move |i| tx.send(i.dimensions()).unwrap());
        let grabbed = rx.recv_timeout(Duration::from_secs(60)).expect("the frame");
        drop(player);
        let still = still(Input::File(file), 0).unwrap().dimensions();
        let _ = std::fs::remove_dir_all(&dir);
        println!("mpv says {said:?}, grabbed {grabbed:?}, still {still:?}");
        assert_eq!(said, [1_280_000, 36]);
        for (w, h) in [grabbed, still] {
            assert!(w > 0 && h > 0 && u64::from(w) * u64::from(h) <= super::DRAWN_MOST, "{w} × {h}");
        }
        // R22.1: the still becomes a texture, whose longest side the graphics card limits.
        assert!(still.0.max(still.1) <= crate::decode::MAX_SIDE, "the still of the slideshow, {still:?}, larger than a texture");
    }

    /// 30 s of a Matroska video with sound whose frames all fail to decode: an H.264 track marked
    /// as MPEG-4 Part 2, the decoder opens and no frame comes out (audit 27/11 V.2a); `video`, more
    /// options of its encoding. Needs an ffmpeg with libx264 and libopus (`test_skip::ffmpeg_lacks`).
    fn picture_that_does_not_decode(video: &[&str]) -> Vec<u8> {
        let dir = std::env::temp_dir().join(format!("eyecansee-v2a-{}-{}", std::process::id(), video.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sound.mkv");
        let args = ["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=30:s=160x120:r=10", "-f", "lavfi", "-i", "sine=d=30", "-c:a", "libopus", "-c:v", "libx264"];
        let made = std::process::Command::new("ffmpeg").args(args).args(video).arg(&file).status().is_ok_and(|s| s.success());
        let bytes = std::fs::read(&file).ok().filter(|_| made);
        let _ = std::fs::remove_dir_all(&dir);
        let mut bytes = bytes.expect("ffmpeg made no video");
        let at = bytes.windows(15).position(|w| w == b"V_MPEG4/ISO/AVC").expect("the codec of the track");
        bytes[at..at + 15].copy_from_slice(b"V_MPEG4/ISO/ASP");
        bytes
    }

    /// Audit 27/11 V.2a (#209): a video whose frames all fail to decode, with sound (here a
    /// Matroska H.264 track marked as MPEG-4 Part 2: the decoder opens, no frame comes out). The
    /// sound played under a spinner to the end of the file, and only then was it said. Said a few
    /// seconds in, and paused. Skipped without libmpv (the Windows CI) or ffmpeg. Without a sound
    /// output (`Player::open_silent`): on a computer with none it failed (Windows 11, 9/12).
    #[test]
    fn sound_under_a_picture_that_does_not_decode() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264", "libopus"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let player = Player::open_silent(stream(picture_that_does_not_decode(&[]))).unwrap();
        // Before its tracks are chosen (`start_tracks`) mpv is at an end too, with nothing to
        // play (see `settled`): the wait below ended there under load, before anything was said.
        let wait = crate::test_wait::Wait::new();
        while player.error().is_none() && player.tracks().is_empty() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let wait = crate::test_wait::Wait::within(60);
        while player.error().is_none() && !player.ended() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (said, at) = (player.error(), player.position());
        // The pause asked is taken a moment after: waited for, not a fixed time a busy machine
        // misses (audit 8/12 V.3).
        let wait = crate::test_wait::Wait::new();
        while said.is_some() && !player.paused() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{said:?} at {at:.1} s: {}", mpv_state(&player));
        assert_eq!(said, Some(Failure::NoPicture), "{}", mpv_state(&player));
        assert!(at < 10.0, "said only at {at:.1} s of the file");
        assert!(player.paused(), "the sound plays on under the message");
    }

    /// NOAO (Windows 11, 9/12): such a video on a computer with no sound output at all. mpv turns the
    /// sound off, and with nothing to keep time it runs through the frames that do not decode as
    /// fast as it reads them: the rule of `sound_under_a_picture_that_does_not_decode` (seconds
    /// of sound with no picture) never began, and it was said only at the end of the file, once
    /// all of it had been read (a file here at once, from a phone or a server as long as reading
    /// all of it takes; here 11 MB, a block at a time). Said a few seconds in here too, and
    /// paused. On Linux in a child process whose sound server cannot be reached
    /// (`in_a_child_without_sound`); elsewhere only on a computer with no sound output (a virtual machine).
    /// Skipped without libmpv or ffmpeg.
    #[test]
    fn no_sound_output_and_a_picture_that_does_not_decode() {
        const CHILD: &str = "EYECANSEE_TEST_NO_SOUND_NO_PICTURE";
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264", "libopus"]) {
            crate::test_skip::skip(&why);
            return;
        }
        #[cfg(target_os = "linux")]
        if std::env::var_os(CHILD).is_none() {
            in_a_child_without_sound("mpv::tests::no_sound_output_and_a_picture_that_does_not_decode", CHILD);
            return;
        }
        #[cfg(not(target_os = "linux"))]
        if sound_output() {
            crate::test_skip::skip("a sound output here: only on a computer without one");
            return;
        }
        let _ = CHILD;
        // 3 Mbit/s: 11 MB, read through a phone or a server.
        let bytes = picture_that_does_not_decode(&["-b:v", "3M", "-minrate", "3M", "-maxrate", "3M", "-bufsize", "1M", "-x264-params", "nal-hrd=cbr", "-s", "320x240"]);
        let second = bytes.len() as f64 / 30.0;
        let paced = Arc::new(Paced { bytes: Bytes(bytes), steps: Default::default(), asked: Default::default() });
        let player = Player::open(Input::Stream(paced.clone()), 0, true, || {}).unwrap();
        let _opened = Opened(paced.clone());
        // Tracks chosen first, as in `sound_under_a_picture_that_does_not_decode`: until then
        // whatever is asked is given.
        let wait = crate::test_wait::Wait::new();
        while player.error().is_none() && player.tracks().is_empty() && !wait.over() {
            if paced.steps.held() {
                paced.steps.give();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Then a block only once the decoders have come to the one before, however slow the
        // computer is (audit N07.4: given by the clock, a late thread found the file read).
        let wait = crate::test_wait::Wait::new();
        while player.error().is_none() && !player.ended() && !wait.over() {
            let asked = paced.asked.load(std::sync::atomic::Ordering::SeqCst) as f64 / second;
            let block = crate::mpv_stream::BLOCK as f64 / second;
            if paced.steps.held() && player.reader_pts().is_some_and(|at| at + block >= asked) {
                paced.steps.give();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Without sound the file's time stays at its start: how far it was read says when, by
        // blocks of 1 MB (2.8 s here); the end is at 30 s.
        let (said, read, ended) = (player.error(), player.reader_pts().unwrap_or(0.0), player.ended());
        let wait = crate::test_wait::Wait::new();
        while said.is_some() && !ended && !player.paused() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{said:?} with {read:.1} s of the file read, ended {ended}: {}", mpv_state(&player));
        assert_eq!(said, Some(Failure::NoPicture), "{}", mpv_state(&player));
        assert!(read < 20.0 && !ended, "said only with {read:.1} s of the file read, ended {ended}: {}", mpv_state(&player));
        assert!(player.paused(), "the file is read on under the message");
    }

    /// NOAO, the other way: a good video with no sound track, at its start and at a place (#211,
    /// opened after a jump that mpv makes before its first frame), is never said to have no
    /// picture while it opens and plays. Skipped without libmpv.
    #[test]
    fn a_good_video_without_sound_is_no_error() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let file = || Input::File(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4").into());
        for at in [None, Some(Place { time: 4.5, paused: false, at_end: false })] {
            let player = Player::open_at(file(), 0, true, at, || {}).unwrap();
            let (wait, mut first) = (crate::test_wait::Wait::new(), None);
            while first.is_none_or(|f: Instant| f.elapsed() < Duration::from_secs(1)) && !wait.over() {
                assert_eq!(player.error(), None, "opened at {at:?}: {}", mpv_state(&player));
                if let Some(size) = player.video_size() {
                    player.set_size(fit(size, 200));
                }
                if player.frame().is_some() {
                    first.get_or_insert_with(Instant::now);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(first.is_some() && !player.paused(), "opened at {at:?}, no frame or paused: {}", mpv_state(&player));
        }
    }

    /// Runs the test `name` again in a child process whose sound server cannot be reached, with
    /// `flag` set for it to know, and fails if it fails: the variables are the whole process's,
    /// and the sound of this computer is not touched.
    #[cfg(target_os = "linux")]
    fn in_a_child_without_sound(name: &str, flag: &str) {
        // ALSA with no configuration at all: mpv cannot reach the sound card either. Through
        // it mpv once opened the card itself, which waited for ever while it was busy (the whole
        // suite with other builds, 24/11/2026), and it must not touch this computer's sound.
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--test-threads", "1", "--nocapture"])
            .env(flag, "1")
            .env("PIPEWIRE_REMOTE", "nowhere")
            .env("PULSE_SERVER", "unix:/nowhere")
            .env("ALSA_CONFIG_PATH", "/dev/null")
            .env("JACK_NO_START_SERVER", "1")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // A child that hangs fails the test, instead of holding the whole suite.
        let wait = crate::test_wait::Wait::within(120);
        while child.try_wait().unwrap().is_none() {
            if wait.over() {
                let _ = child.kill();
                panic!("the child with no sound output did not end in time");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        println!("{said}");
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }

    /// #327: a file with sound only, with no sound output that opens, says why instead of a
    /// spinner forever (mpv loads it, then drops it with `AO_INIT_FAILED`). In a child process
    /// whose sound server cannot be reached: the variables are the whole process's, and the
    /// sound of this computer is not touched. Linux only; skipped without libmpv.
    #[test]
    #[cfg(target_os = "linux")]
    fn sound_without_an_output_says_why() {
        const CHILD: &str = "EYECANSEE_TEST_NO_SOUND";
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if std::env::var_os(CHILD).is_none() {
            in_a_child_without_sound("mpv::tests::sound_without_an_output_says_why", CHILD);
            return;
        }
        let audio = Player::open(stream(silence()), 0, true, || {}).unwrap();
        assert_eq!(settled(&audio), Some(Failure::NoSound), "{}", mpv_state(&audio));
    }

    impl Reader for Slow {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            if self.1 {
                std::thread::sleep(Duration::from_millis(15) + Duration::from_secs_f64(len as f64 / 30e6));
            }
            self.0.read(offset, len)
        }
    }

    /// The pixels a frame is drawn into: as many as asked, all zero, freed as any Vec.
    #[test]
    fn pixels_come_zeroed() {
        let p = zeroed_pixels(1920 * 1080);
        assert_eq!(p.len(), 1920 * 1080);
        assert!(p.iter().all(|c| *c == Color32::TRANSPARENT));
        assert!(zeroed_pixels(0).is_empty());
    }

    #[test]
    fn sizes_and_clock() {
        assert_eq!(fit([2560, 1440], 256), [256, 144]);
        assert_eq!(fit([1080, 1920], 256), [144, 256]);
        assert_eq!(fit([100, 50], 256), [100, 50]);
        assert_eq!(fit([2560, 1440], 0), [2560, 1440]);
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
    }

    fn player_size(player: &Player) -> [u32; 2] {
        let wait = crate::test_wait::Wait::within(60);
        while !wait.over() {
            if let Some(s) = player.video_size() {
                return s;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no video size");
    }

    /// `EYECANSEE_VIDEO=<file> [EYECANSEE_VIDEO_SIZE=<longer side drawn>] [EYECANSEE_MPV_DOWNLOADED=1] cargo test --release video_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs libmpv and a video: EYECANSEE_VIDEO"]
    fn video_live() {
        // The downloaded engine instead of the system's (`XDG_DATA_HOME`/`LOCALAPPDATA` where it is).
        if std::env::var_os("EYECANSEE_MPV_DOWNLOADED").is_some() {
            crate::engine::set_choice(crate::settings::EngineChoice::Downloaded);
        }
        let path = std::path::PathBuf::from(std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO"));
        let t = Instant::now();
        let img = still(Input::File(path.clone()), 256).unwrap();
        println!("still {}x{} in {:?}", img.width(), img.height(), t.elapsed());
        println!("{:?}", info(Input::File(path.clone())).unwrap()); // the metadata panel reads this
        if let Ok(out) = std::env::var("EYECANSEE_VIDEO_STILL") {
            img.save(out).unwrap();
        }
        assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]), "black frame");
        let t = Instant::now();
        // As a phone: ~30 MB/s and some milliseconds for every request (EYECANSEE_VIDEO_SLOW=1).
        let slow = std::env::var_os("EYECANSEE_VIDEO_SLOW").is_some();
        let stream = || Input::Stream(Arc::new(Slow(Bytes(std::fs::read(&path).unwrap()), slow)));
        let img = still(stream(), 256).unwrap();
        println!("still through a Reader {}x{} in {:?}", img.width(), img.height(), t.elapsed());
        let player = Player::open(stream(), 100, false, || {}).unwrap();
        let side = std::env::var("EYECANSEE_VIDEO_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(1280);
        player.set_size(fit(player_size(&player), side));
        let t = Instant::now();
        let mut frames = 0;
        while t.elapsed() < Duration::from_secs(3) {
            if player.frame().is_some() {
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("{frames} frames in 3 s, position {:.2} of {:.1} s, fps {:?}", player.position(), player.duration(), player.mpv.property::<f64>("container-fps", FORMAT_DOUBLE));
        assert!(frames > 30, "too few frames");
    }

    /// `EYECANSEE_VIDEO=<file> cargo test --release volume_live -- --ignored --nocapture`: volume and
    /// mute given at the opening are those of the first frame, and change while it plays.
    #[test]
    #[ignore = "needs libmpv and a video: EYECANSEE_VIDEO"]
    fn volume_live() {
        let path = std::path::PathBuf::from(std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO"));
        let player = Player::open(Input::File(path), 35, true, || {}).unwrap();
        player_size(&player);
        let volume = || player.mpv.property::<f64>("volume", FORMAT_DOUBLE);
        let mute = || player.mpv.property::<c_int>("mute", FORMAT_FLAG);
        println!("audio {}, volume {:?}, mute {:?}", player.has_audio(), volume(), mute());
        assert_eq!((volume(), mute()), (Some(35.0), Some(1)));
        player.set_volume(70);
        player.set_mute(false);
        assert_eq!((volume(), mute()), (Some(70.0), Some(0)));
        player.set_volume(250);
        assert_eq!(volume(), Some(100.0));
    }

    /// How fast this computer decodes and draws a video with the software renderer, as fast as it
    /// can (#17): frames a second at the size of the window, `EYECANSEE_VIDEO_SIZE` (default
    /// 2560x1440), for 10 s; `EYECANSEE_HWDEC` as mpv's `hwdec`. `EYECANSEE_VIDEO=<file> cargo test --release render_speed_live -- --ignored --nocapture`
    #[test]
    #[ignore = "a measure: libmpv and EYECANSEE_VIDEO, in --release"]
    fn render_speed_live() {
        let file = std::path::PathBuf::from(std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO"));
        let room = std::env::var("EYECANSEE_VIDEO_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([2560u32, 1440]);
        let signal = Arc::new(Signal::default());
        let s = signal.clone();
        // `EYECANSEE_HWDEC=no`: decoded by the processor too, as on a computer without a card that decodes it.
        let hwdec = std::env::var("EYECANSEE_HWDEC").unwrap_or_else(|_| crate::mpv_player::hwdec().into());
        // `EYECANSEE_MPV_OPTS=zimg-scaler=bilinear,zimg-dither=no`: more of mpv's options.
        let extra = std::env::var("EYECANSEE_MPV_OPTS").unwrap_or_default();
        let mut options = vec![("hwdec", hwdec.as_str()), ("ao", "null"), ("untimed", "yes"), ("video-sync", "desync")];
        options.extend(extra.split(',').filter_map(|o| o.split_once('=')));
        let mpv = Mpv::new(&options, move || s.raise()).unwrap();
        let mut mpv = mpv;
        mpv.load(Input::File(file)).unwrap();
        let start = Instant::now();
        let (mut frames, mut drawing, mut size) = (0u32, Duration::ZERO, None);
        while start.elapsed() < Duration::from_secs(10) {
            signal.wait(Duration::from_millis(100));
            if mpv.update() & UPDATE_FRAME == 0 {
                continue;
            }
            let Some(video) = size.or_else(|| mpv.size()) else { continue };
            size = Some(video);
            let scale = (room[0] as f64 / video[0] as f64).min(room[1] as f64 / video[1] as f64).min(1.0);
            let drawn = [(video[0] as f64 * scale) as u32, (video[1] as f64 * scale) as u32];
            let t = Instant::now();
            let _ = mpv.draw_frame(drawn, false);
            drawing += t.elapsed();
            frames += 1;
        }
        let secs = start.elapsed().as_secs_f64();
        println!(
            "{size:?} drawn into {room:?}: {frames} frames in {secs:.1} s = {:.1} fps, a draw {:.1} ms, hwdec {:?}, dropped {:?}",
            frames as f64 / secs,
            drawing.as_secs_f64() * 1000.0 / frames.max(1) as f64,
            mpv.string("hwdec-current"),
            mpv.property::<i64>("frame-drop-count", FORMAT_INT64)
        );
    }

    /// MV1 (16/12), the other way round: a file mpv cannot play, or one with nothing to play,
    /// still comes to an end or says why, as before. `ended` waits for the tracks to be chosen,
    /// which a file mpv does not load never gets to: none may stay "playing" with neither, or the
    /// slideshow would stay on it and a Motion Photo would not go back to its photo. Waited for
    /// past the tracks chosen, where mpv was at an end before any of them. Skipped without libmpv
    /// (the Windows CI).
    #[test]
    fn a_video_that_cannot_play_still_ends_or_says_why() {
        if !available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-mv1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (noisy, empty, lines) = (dir.join("broken.mp4"), dir.join("empty.mp4"), dir.join("lines.srt"));
        std::fs::write(&noisy, noise(20_000)).unwrap();
        std::fs::write(&empty, b"").unwrap();
        // Subtitles alone: a file mpv loads with no picture and no sound to play.
        std::fs::write(&lines, "1\n00:00:00,000 --> 00:00:01,000\nMADE UP LINE\n").unwrap();
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let inputs = [
            ("noise, file", Input::File(noisy)),
            ("empty file", Input::File(empty)),
            ("subtitles only", Input::File(lines)),
            ("noise, stream", stream(noise(20_000))),
            ("header and noise", stream(header_and_noise())),
            ("stream cut", Input::Stream(Arc::new(Failing(Bytes(good), 10_000)))),
            ("sound only", stream(silence())),
        ];
        // As on `main` before MV1 (16/12, `d803087e`): what each says, over or not. One that mpv
        // does not load says why and is not over; the others come to their end.
        let read = Failure::Read("error-device-gone\u{1}USB 3-2".into());
        let expected = [
            ("noise, file", Some(Failure::NotVideo), false),
            ("empty file", Some(Failure::NotVideo), false),
            ("subtitles only", None, true),
            ("noise, stream", Some(Failure::NotVideo), false),
            ("header and noise", Some(Failure::NoPicture), true),
            ("stream cut", Some(read), false),
            ("sound only", None, true),
        ];
        let mut seen = Vec::new();
        for (name, input) in inputs {
            let player = Player::open_silent(input).unwrap();
            let wait = crate::test_wait::Wait::within(60);
            // One that comes to an end is waited for there: what it says can come a moment before.
            let ends = expected.iter().any(|e| e.0 == name && e.2);
            while !(if ends { player.tracks_ready() && player.ended() } else { player.error().is_some() }) && !wait.over() {
                std::thread::sleep(Duration::from_millis(20));
            }
            seen.push((name, player.error(), player.ended(), player.tracks_ready(), mpv_state(&player)));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(wait_closed(crate::test_wait::limit(60)), "a player still closing");
        for s in &seen {
            println!("{s:?}");
        }
        let found: Vec<_> = seen.into_iter().map(|s| (s.0, s.1, s.2)).collect();
        assert_eq!(found, expected);
    }
}

#[cfg(test)]
mod info_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    /// What the test itself says to the listener of `audit_4_6_playlist_reference`.
    const MARK: &[u8] = b"made up: the test itself";

    /// Audit 4.6: a file named as a video whose content points at a web address: an M3U playlist
    /// and an mpv EDL (both read by mpv itself; FFmpeg does not take HLS from a ".mp4" name).
    /// Making its thumbnail, reading what it says about itself, or playing it must not call that
    /// address. Skipped without libmpv (the Windows CI).
    #[test]
    fn audit_4_6_playlist_reference() {
        if !super::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        server.set_nonblocking(true).unwrap();
        let (calls, marks, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (c, m, s) = (calls.clone(), marks.clone(), stop.clone());
        // Every call is counted and closed at once: mpv does not wait for an answer.
        let listener = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                let Ok((mut socket, _)) = server.accept() else {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                use std::io::Read;
                let mut request = [0u8; 200];
                socket.set_nonblocking(false).unwrap();
                socket.set_read_timeout(Some(crate::test_wait::limit(60))).unwrap();
                let n = socket.read(&mut request).unwrap_or(0);
                if request[..n] == *MARK {
                    m.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                println!("request: {:?}", String::from_utf8_lossy(&request[..n]));
                c.fetch_add(1, Ordering::SeqCst);
            }
        });
        // The calls of a file are all made once mpv is closed. They are answered in the order they
        // came: once a call of the test itself, made after them, is, they have all been counted.
        let new_calls = || {
            assert!(super::wait_closed(crate::test_wait::limit(60)), "a player still closing");
            let before = marks.load(Ordering::SeqCst);
            std::io::Write::write_all(&mut std::net::TcpStream::connect(("127.0.0.1", port)).unwrap(), MARK).unwrap();
            crate::test_wait::Wait::within(60).until("the test's own call answered", || marks.load(Ordering::SeqCst) > before);
            calls.swap(0, Ordering::SeqCst)
        };
        let dir = std::env::temp_dir().join(format!("eyecansee-audit-4-6-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("http://127.0.0.1:{port}/clip.mp4");
        let files = [
            ("holiday.mp4", format!("#EXTM3U\n{url}\n")),
            ("trip.mp4", format!("# mpv EDL v0\n{url}\n")),
        ]
        .map(|(name, text)| {
            let file = dir.join(name);
            std::fs::write(&file, text).unwrap();
            file
        });
        // The thumbnail and the facts of the file, five times each (mpv is closed as soon as the
        // playlist ends: whether the address is reached could depend on who is faster).
        let (mut by_still, mut by_info) = (0, 0);
        for file in &files {
            for _ in 0..5 {
                let still = super::still(super::Input::File(file.clone()), 256).map(|i| i.dimensions());
                println!("still: {still:?}");
            }
            by_still += new_calls();
            for _ in 0..5 {
                let info = super::info(super::Input::File(file.clone())).map(|i| i.duration);
                println!("info: {info:?}");
            }
            by_info += new_calls();
        }
        // The viewer: the files opened as videos to play.
        let players: Vec<_> = files.iter().map(|f| super::Player::open(super::Input::File(f.clone()), 0, true, || {})).collect();
        println!("players open: {:?}", players.iter().map(Result::is_ok).collect::<Vec<_>>());
        // Until mpv has done with each file: it says why it does not play it, or is at its end.
        for p in players.iter().flatten() {
            let wait = crate::test_wait::Wait::within(60);
            wait.until("the file played or refused", || p.error().is_some() || p.ended());
            println!("player: {:?}, ended {}", p.error(), p.ended());
        }
        drop(players);
        let by_player = new_calls();
        stop.store(true, Ordering::SeqCst);
        listener.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        println!("address called: {by_still} times by the thumbnail, {by_info} by the facts, {by_player} by the player");
        assert_eq!((by_still, by_info, by_player), (0, 0, 0));
    }

    /// `EYECANSEE_VIDEO=<file> cargo test info_tags_live -- --ignored --nocapture`: the tags libmpv reports.
    #[test]
    #[ignore = "needs libmpv and a video: EYECANSEE_VIDEO"]
    fn info_tags_live() {
        let file = std::path::PathBuf::from(std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO"));
        let info = super::info(super::Input::File(file)).unwrap();
        println!("tags: {:?}\nduration {:?} video {:?}", info.tags, info.duration, info.video);
    }

}
