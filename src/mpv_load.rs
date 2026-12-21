//! libmpv found and loaded: the system's library or the downloaded component (`component.rs`),
//! chosen by the option in `engine.rs` and by the version, and the functions we call from it
//! (`Api`). Split from `mpv.rs` on 2026-10-29.

use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::engine::{self, Source, Status};
use crate::mpv::{Event, FORMAT_STRING, Handle, OpenFn, Param, Render};

#[cfg(windows)]
const NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];
#[cfg(not(windows))]
// libmpv.so.1: Ubuntu 22.04 (mpv 0.34, checked in a container on 2026-10-27: same calls work).
const NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

/// The oldest libmpv EyeCanSee works with: client API 1.109 (mpv 0.33.0, November 2020), which
/// added the software renderer (`MPV_RENDER_API_TYPE_SW`, the `sw` of `Mpv::new`) that gives us
/// the frames. Everything else we call is older: `mpv_stream_cb_add_ro` is API 1.106 (mpv 0.30),
/// the properties and commands date from the 0.2x days. libmpv 2.x (mpv 0.35 on) only removed
/// APIs we never used. Oldest one tried: mpv 0.34 (API 1.109) of Ubuntu 22.04, in a container.
pub const MIN_API: (u32, u32) = (1, 109);
pub const MIN_TEXT: &str = "1.109 (mpv 0.33)";

pub(crate) struct Api {
    pub(crate) create: unsafe extern "C" fn() -> Handle,
    pub(crate) initialize: unsafe extern "C" fn(Handle) -> c_int,
    pub(crate) set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    pub(crate) command: unsafe extern "C" fn(Handle, *const *const c_char) -> c_int,
    pub(crate) command_async: unsafe extern "C" fn(Handle, u64, *const *const c_char) -> c_int,
    /// Commands as input.conf writes them, several with `;` between them (`Mpv::command_list`);
    /// in client.h since the first stable API (1.0, mpv 0.4).
    pub(crate) command_string: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    pub(crate) wakeup: unsafe extern "C" fn(Handle),
    pub(crate) get_property: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    pub(crate) wait_event: unsafe extern "C" fn(Handle, f64) -> *const Event,
    pub(crate) terminate_destroy: unsafe extern "C" fn(Handle),
    pub(crate) render_create: unsafe extern "C" fn(*mut Render, Handle, *mut Param) -> c_int,
    pub(crate) render_set_update_callback: unsafe extern "C" fn(Render, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    pub(crate) render_update: unsafe extern "C" fn(Render) -> u64,
    pub(crate) render: unsafe extern "C" fn(Render, *mut Param) -> c_int,
    pub(crate) render_free: unsafe extern "C" fn(Render),
    pub(crate) stream_cb_add_ro: unsafe extern "C" fn(Handle, *const c_char, *mut c_void, OpenFn) -> c_int,
    pub(crate) free: unsafe extern "C" fn(*mut c_void),
    /// Its client API, major and minor (`api_pair`).
    pub(crate) version: (u32, u32),
    pub(crate) _lib: std::mem::ManuallyDrop<libloading::Library>,
}

/// Loaded once found; until then looked for again at every call (the component may arrive).
pub(crate) fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Api> = OnceLock::new();
    if let Some(api) = API.get() {
        return Ok(api);
    }
    let api = load()?;
    Ok(API.get_or_init(|| api))
}

/// What a libmpv is: its client API (`mpv_client_api_version`, major and minor), its
/// `mpv-version` ("mpv 0.41.0") and its decoders, read through a handle of its own that shows nothing.
pub struct Version {
    pub api: (u32, u32),
    pub mpv: String,
    /// The `driver` of each entry of `decoder-list`; `None` when it could not be read.
    pub decoders: Option<Vec<String>>,
}

impl Version {
    fn text(&self) -> String {
        format!("{} (API {}.{})", self.mpv, self.api.0, self.api.1)
    }

    /// Whether "Automatic" takes it: recent enough and with the phones' decoders (issue #67).
    fn fit(&self) -> engine::Fit {
        engine::fit(self.api >= MIN_API, self.decoders.as_deref())
    }
}

/// The decoders' names in `decoder-list` read as a string: a list property is a node, which
/// libmpv prints as JSON (`print_node` in mpv's options/m_option.c), each entry with `codec`,
/// `driver` and `description` (DOCS/man/input.rst). Read right after `mpv_initialize`: it needs
/// no file. The `driver` is the decoder ("h264", "libopenh264", "h264_cuvid").
pub fn parse_decoders(json: &str) -> Option<Vec<String>> {
    #[derive(serde::Deserialize)]
    struct Entry {
        driver: String,
    }
    let list: Vec<Entry> = serde_json::from_str(json).ok()?;
    Some(list.into_iter().map(|e| e.driver).collect())
}

/// `mpv_client_api_version` packs the version as `(major << 16) | minor`.
pub fn api_pair(v: u64) -> (u32, u32) {
    ((v >> 16) as u32, (v & 0xffff) as u32)
}

fn version_of(lib: &libloading::Library) -> Option<Version> {
    // SAFETY: signatures from client.h; the handle is destroyed before returning.
    unsafe {
        let api_version: libloading::Symbol<unsafe extern "C" fn() -> std::ffi::c_ulong> = lib.get(b"mpv_client_api_version\0").ok()?;
        // `c_ulong` is 32 bits on Windows and 64 on Linux.
        #[allow(clippy::unnecessary_cast)]
        let api = api_pair((api_version)() as u64);
        let create: libloading::Symbol<unsafe extern "C" fn() -> Handle> = lib.get(b"mpv_create\0").ok()?;
        let set: libloading::Symbol<unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int> = lib.get(b"mpv_set_option_string\0").ok()?;
        let initialize: libloading::Symbol<unsafe extern "C" fn(Handle) -> c_int> = lib.get(b"mpv_initialize\0").ok()?;
        let get: libloading::Symbol<unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int> = lib.get(b"mpv_get_property\0").ok()?;
        let free: libloading::Symbol<unsafe extern "C" fn(*mut c_void)> = lib.get(b"mpv_free\0").ok()?;
        let destroy: libloading::Symbol<unsafe extern "C" fn(Handle)> = lib.get(b"mpv_terminate_destroy\0").ok()?;
        let handle = create();
        if handle.is_null() {
            return Some(Version { api, mpv: String::new(), decoders: None });
        }
        set(handle, c"terminal".as_ptr(), c"no".as_ptr());
        let read = |name: &std::ffi::CStr| {
            let mut value: *mut c_char = std::ptr::null_mut();
            if get(handle, name.as_ptr(), FORMAT_STRING, &mut value as *mut *mut c_char as *mut c_void) < 0 || value.is_null() {
                return None;
            }
            let text = std::ffi::CStr::from_ptr(value).to_string_lossy().into_owned();
            free(value as *mut c_void);
            Some(text)
        };
        let (mut mpv, mut decoders) = (String::new(), None);
        if initialize(handle) >= 0 {
            mpv = read(c"mpv-version").unwrap_or_default();
            decoders = read(c"decoder-list").as_deref().and_then(parse_decoders);
        }
        destroy(handle);
        if let Some(d) = &decoders {
            log!("libmpv {mpv}: {} decoders, without {:?}", d.len(), engine::lacking(d));
        }
        Some(Version { api, mpv, decoders })
    }
}

/// The system's libmpv (next to the exe on Windows), looked at once and kept loaded: a libmpv
/// that was initialized must not be unloaded (`dlclose` after `version_of` left a thread of it
/// running, which crashed when the test ended, 2026-10-29).
fn system() -> Option<&'static Version> {
    static SYSTEM: OnceLock<Option<(libloading::Library, Version)>> = OnceLock::new();
    // SAFETY: libmpv runs no code of its own when loaded.
    let found = || unsafe { system_places().iter().find_map(|n| libloading::Library::new(n).ok()) };
    SYSTEM.get_or_init(|| found().and_then(|lib| version_of(&lib).map(|v| (lib, v)))).as_ref().map(|(_, v)| v)
}

/// Windows: from here on a library asked for by its name alone is looked for only in the
/// program's folder, in System32 and in folders added on purpose, no longer in the current folder
/// or in the `PATH`. The current folder is often the folder of a picture opened with a double
/// click, which holds whatever came with the picture. Called first in `main`, before any library
/// is loaded by name; a library loaded with its full path (the video and CAD engines) is found
/// as before. Nothing elsewhere.
pub(crate) fn search_safely() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, SetDefaultDllDirectories};
        // SAFETY: changes the folders this process looks in for libraries; no pointers.
        if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) } == 0 {
            log!("libraries: SetDefaultDllDirectories failed: {}", std::io::Error::last_os_error());
        }
    }
}

/// Where the system's libmpv is looked for, in order.
fn system_places() -> Vec<PathBuf> {
    let exe = std::env::current_exe().ok();
    places(NAMES, exe.as_deref().and_then(Path::parent), cfg!(windows))
}

/// The libraries `names` looked for by the program in `exe_dir`, on Windows (`windows`) or not.
/// On Windows only next to the program, each by its full path: given a name alone, Windows also
/// looks in the current folder, which is the folder of a picture opened with a double click.
/// Elsewhere by the name, as the system finds its libraries.
fn places(names: &[&str], exe_dir: Option<&Path>, windows: bool) -> Vec<PathBuf> {
    match (windows, exe_dir) {
        (true, Some(dir)) => names.iter().map(|n| dir.join(n)).collect(),
        (true, None) => Vec::new(),
        (false, _) => names.iter().map(PathBuf::from).collect(),
    }
}

fn downloaded() -> Option<PathBuf> {
    crate::component::VIDEO.as_ref().and_then(crate::component::on_disk)
}

/// Where the loaded libmpv came from and its version, once loaded.
static USED: OnceLock<(Source, String)> = OnceLock::new();

/// For the viewer, the menu bar and the Options.
pub fn status() -> Status {
    if let Some((src, v)) = USED.get() {
        return Status::Ready(*src, v.clone());
    }
    let found = system().map(|v| (v.fit(), v.text()));
    engine::status(engine::choice(), found, downloaded().is_some(), MIN_TEXT, |src| match src {
        Source::System => system().map(Version::text).unwrap_or_default(),
        Source::Downloaded => crate::component::VIDEO.map(|c| format!("mpv {}", c.version)).unwrap_or_default(),
    })
}

fn load() -> Result<Api, String> {
    // Debug only: a computer without libmpv, to see the download (EYECANSEE_NO_MPV=1).
    if cfg!(debug_assertions) && std::env::var_os("EYECANSEE_NO_MPV").is_some() {
        return Err("EYECANSEE_NO_MPV".into());
    }
    // The system's when the option allows it and it fits (recent, phones' decoders), else the
    // downloaded component.
    let downloaded = downloaded();
    let src = engine::pick(engine::choice(), system().map(|v| v.fit() == engine::Fit::Yes), downloaded.is_some()).ok_or_else(|| format!("{} not found", NAMES[0]))?;
    let lib = match src {
        // SAFETY: libmpv runs no code of its own when loaded.
        Source::System => unsafe { system_places().iter().find_map(|n| libloading::Library::new(n).ok()) }.ok_or_else(|| format!("{} not found", NAMES[0])),
        Source::Downloaded => downloaded.ok_or_else(|| format!("{} not found", NAMES[0])).and_then(|p| open_downloaded(&p)),
    }
    .inspect_err(|e| failed(e))?;
    let version = version_of(&lib).map(|v| v.text()).unwrap_or_default();
    log!("libmpv: {src:?}, {version}");
    let _ = USED.set((src, version));
    open(lib)
}

/// The downloaded libmpv. On Windows it asks for `vulkan-1.dll`, which only a video card's driver
/// installs: without one (a virtual machine, the basic display driver) Windows refuses it with
/// error 126, and the restart asked for never helped. The loader that comes in the component is
/// then loaded first, by its full path, and libmpv once more: a computer with its own keeps it.
fn open_downloaded(p: &Path) -> Result<libloading::Library, String> {
    // SAFETY: libmpv and the Vulkan loader run no code of their own when loaded.
    let first = match unsafe { libloading::Library::new(p) } {
        Ok(lib) => return Ok(lib),
        Err(e) => why(&e),
    };
    let loader = p.with_file_name("vulkan-1.dll");
    if !loader.is_file() {
        return Err(first);
    }
    // SAFETY: as above. Kept loaded for good: libmpv's import of it resolves to this module.
    let vulkan = unsafe { libloading::Library::new(&loader) }.map_err(|e| format!("{first}; {}: {}", loader.display(), why(&e)))?;
    std::mem::forget(vulkan);
    // SAFETY: as above.
    unsafe { libloading::Library::new(p) }.map_err(|e| why(&e))
}

/// A library that could not be loaded, or a function not found in it, with the system's reason
/// ("The specified module could not be found. (os error 126)", "undefined symbol: mpv_create"),
/// which libloading keeps as the source of its own message ("dlopen failed"); also for the CAD
/// engine (`occt.rs`).
pub(crate) fn why(e: &libloading::Error) -> String {
    match std::error::Error::source(e) {
        Some(s) => format!("{e}: {s}"),
        None => e.to_string(),
    }
}

/// The last reason the video engine could not be loaded, for the add-on's card; logged when it
/// changes, not at every frame that asks again.
static FAILED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn failed(e: &str) {
    let mut last = FAILED.lock().unwrap_or_else(|p| p.into_inner());
    if last.as_deref() != Some(e) {
        log!("libmpv: ERROR {e}");
        *last = Some(e.to_string());
    }
}

/// Why the downloaded engine is on disk but not in use (`video.rs`, the restart card).
pub fn load_error() -> Option<String> {
    FAILED.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// The functions we call, from the library found. `ManuallyDrop`: a library we could not use
/// stays loaded (see `system`); the one in use lives in a static anyway.
fn open(lib: libloading::Library) -> Result<Api, String> {
    let lib = std::mem::ManuallyDrop::new(lib);
    // SAFETY: the signatures are those of client.h and render.h.
    unsafe {
        macro_rules! sym {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes()).map_err(|e| why(&e))?
            };
        }
        Ok(Api {
            create: sym!("mpv_create"),
            initialize: sym!("mpv_initialize"),
            set_option_string: sym!("mpv_set_option_string"),
            command: sym!("mpv_command"),
            command_async: sym!("mpv_command_async"),
            command_string: sym!("mpv_command_string"),
            wakeup: sym!("mpv_wakeup"),
            get_property: sym!("mpv_get_property"),
            wait_event: sym!("mpv_wait_event"),
            terminate_destroy: sym!("mpv_terminate_destroy"),
            render_create: sym!("mpv_render_context_create"),
            render_set_update_callback: sym!("mpv_render_context_set_update_callback"),
            render_update: sym!("mpv_render_context_update"),
            render: sym!("mpv_render_context_render"),
            render_free: sym!("mpv_render_context_free"),
            stream_cb_add_ro: sym!("mpv_stream_cb_add_ro"),
            free: sym!("mpv_free"),
            // `c_ulong` is 32 bits on Windows and 64 on Linux.
            #[allow(clippy::unnecessary_cast)]
            version: api_pair(lib.get::<unsafe extern "C" fn() -> std::ffi::c_ulong>(b"mpv_client_api_version\0").map_err(|e| e.to_string())?() as u64),
            _lib: lib,
        })
    }
}

/// libmpv could be loaded.
pub fn available() -> bool {
    api().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A downloaded libmpv that cannot be loaded says why; with a `vulkan-1.dll` next to it, that
    /// one is tried first (here neither is a library: the message names the loader).
    #[test]
    fn downloaded_engine_errors() {
        let dir = std::env::temp_dir().join(format!("eyecansee-mpv-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lib = dir.join("libmpv-2.dll");
        std::fs::write(&lib, b"not a library").unwrap();
        let alone = open_downloaded(&lib).err().unwrap();
        assert!(!alone.is_empty() && !alone.contains("vulkan-1.dll"), "{alone}");
        std::fs::write(dir.join("vulkan-1.dll"), b"not a library either").unwrap();
        let with_loader = open_downloaded(&lib).err().unwrap();
        assert!(with_loader.starts_with(&alone) && with_loader.contains("vulkan-1.dll"), "{with_loader}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A libmpv without one of our functions (too old) names the missing one, as with libloading
    /// 0.8: the system's reason, not only "dlsym failed".
    #[cfg(target_os = "linux")]
    #[test]
    fn missing_function_named() {
        // SAFETY: the C library is already loaded in every process; nothing of it is called.
        let libc = unsafe { libloading::Library::new("libc.so.6") }.unwrap();
        let e = open(libc).err().unwrap();
        assert!(e.contains("undefined symbol: mpv_create"), "{e}");
    }

    #[test]
    fn api_versions() {
        assert_eq!(api_pair(0x0001_006D), (1, 109));
        assert_eq!(api_pair(0x0002_0006), (2, 6));
        assert!((1, 109) >= MIN_API);
        assert!((1, 108) < MIN_API);
    }

    #[test]
    fn decoder_list() {
        // As libmpv 0.41 prints it (shortened).
        let json = r#"[{"codec":"h264","driver":"h264","description":"H.264 / AVC"},{"codec":"h264","driver":"libopenh264","description":"OpenH264"},{"codec":"hevc","driver":"hevc_qsv","description":"HEVC (QSV)"}]"#;
        assert_eq!(parse_decoders(json).unwrap(), ["h264", "libopenh264", "hevc_qsv"]);
        assert_eq!(parse_decoders("[]").unwrap(), Vec::<String>::new());
        assert_eq!(parse_decoders("decoders"), None);
    }

    /// On Windows the system's libmpv is looked for only next to the program, by its full path:
    /// a name alone is also looked for in the current folder, which is the folder of a picture
    /// opened with a double click. Elsewhere by its name, as the system finds its libraries.
    #[test]
    fn places_of_the_system_library() {
        let names = ["libmpv-2.dll", "mpv-2.dll"];
        let dir = Path::new("/opt/EyeCanSee");
        let on_windows = places(&names, Some(dir), true);
        assert_eq!(on_windows, [dir.join("libmpv-2.dll"), dir.join("mpv-2.dll")]);
        assert_eq!(places(&names, None, true), Vec::<PathBuf>::new(), "no folder of the program: nothing");
        assert_eq!(places(&["libmpv.so.2"], Some(dir), false), [PathBuf::from("libmpv.so.2")]);
    }

    /// The system's libmpv and what "Automatic" makes of it, on this computer:
    /// `cargo test system_mpv_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the system's libmpv"]
    fn system_mpv_live() {
        let v = system().expect("no libmpv on this computer");
        println!("{} decoders {:?}: {:?}", v.text(), v.decoders.as_ref().map(Vec::len), v.fit());
        assert!(v.decoders.is_some());
    }
}
