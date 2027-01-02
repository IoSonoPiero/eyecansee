//! Add-ons downloaded the first time they are needed, not shipped in the package: the video
//! engine, libmpv, which carries patented decoders (HEVC), and FFmpeg, which converts videos.
//! The file comes from a release of ours ("components"); its SHA-256 is written here, in the
//! signed executable, so a different file is refused.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::download_fault as dl;
use crate::fault::said;

pub(crate) mod copies;
mod download;
pub use download::Download;
pub(crate) use download::{begin, fetch, stream};

#[derive(Clone, Copy)]
pub struct Component {
    /// What it is and which version: it goes in `dir()/<kind>-<version>/`, so a new EyeCanSee that
    /// wants another version asks for it, and the old ones are deleted once it is there.
    pub kind: &'static str,
    pub version: &'static str,
    /// Name of the file in its folder (the library to load).
    pub file: &'static str,
    /// gzip-compressed: the file itself, or with `archive` a tar of it and the libraries it needs.
    pub url: &'static str,
    pub archive: bool,
    /// SHA-256 of what is downloaded (the .gz).
    pub sha256: &'static str,
    /// Bytes downloaded.
    pub size: u64,
    /// The version people see, next to its name in the add-ons (Piero, 23/11/2026): EyeCanSee's
    /// own number for the engines (1.0, then 1.1 at the first update), FFmpeg's for FFmpeg.
    pub shown: &'static str,
}

/// libmpv for Windows: `libmpv-2.dll` of zhongfly/mpv-winbuild 2026-11-29 (shinchiro's
/// mpv-winbuild-cmake scripts, whose own releases stopped on 2026-11-11), mpv git 6a98198312,
/// self-contained (124 MB) but for `vulkan-1.dll`, which Windows has only with a video card
/// driver: the Khronos loader 1.4.350.1 (Fedora's mingw64-vulkan-loader, Apache-2.0) comes
/// next to it, with its licence (49 MB compressed; `mpv_load::open_downloaded`). The archive
/// took the place of the bare `.dll.gz` of the same day, which no published version used
/// (Piero, 30/11/2026). Before: shinchiro 20261021 (#172).
#[cfg(windows)]
pub const VIDEO: Option<Component> = Some(Component {
    kind: "libmpv",
    version: "20261129",
    file: "libmpv-2.dll",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/libmpv-2-windows-x64-20261129.tar.gz",
    archive: true,
    sha256: "a9f9fc943fc68623f69bfb7f53b8a7880af305757af2b3b9fc924b3b452902f7",
    size: 49_167_477,
    shown: "1.1",
});

/// libmpv for Linux, used when the system has none (the AppImage on a live system):
/// `tools/build-mpv-linux.sh`, mpv 0.42.0 with FFmpeg 9.1, dav1d 1.5.5 and libplacebo inside,
/// built on Ubuntu 22.04 (glibc 2.35), with libass and three libraries it needs (28 MB, 12 MB
/// compressed). Build 3 (#172): build 2 had FFmpeg 9.0.2, build 1 also dav1d 1.5.4.
#[cfg(not(windows))]
pub const VIDEO: Option<Component> = Some(Component {
    kind: "libmpv",
    version: "0.42.0-3",
    file: "libmpv.so.2",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/libmpv-linux-x64-0.42.0-3.tar.gz",
    archive: true,
    sha256: "427287ecfb5b05bebad812410ac9f75c6dd8c1d0e4979581000621ad62d67191",
    size: 12_078_277,
    shown: "1.1",
});

/// FFmpeg 9.1 of BtbN/FFmpeg-Builds (`autobuild-2026-11-29-12-41`, `ffmpeg-n9.1-7-gb19b76de55-*-gpl-9.1`), only the
/// `ffmpeg` program and its licence: converts videos (`ffmpeg.rs`). Used when the system has none.
#[cfg(windows)]
pub const FFMPEG: Option<Component> = Some(Component {
    kind: "ffmpeg",
    version: "9.1-20261129",
    file: "ffmpeg.exe",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/ffmpeg-windows-x64-9.1-20261129.tar.gz",
    archive: true,
    sha256: "84f20c56e296f65e0e13aeeb45f577c63ef4d2844f10e0604669b8f88830f02e",
    size: 67_319_701,
    shown: "9.1",
});

#[cfg(not(windows))]
pub const FFMPEG: Option<Component> = Some(Component {
    kind: "ffmpeg",
    version: "9.1-20261129",
    file: "ffmpeg",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/ffmpeg-linux-x64-9.1-20261129.tar.gz",
    archive: true,
    sha256: "f341d6fa64fc8d35a65d413cf513df0f9ce264ea64cfab8f631aad4a2f426691",
    size: 71_121_207,
    shown: "9.1",
});

/// The CAD engine (`occt_engine.rs`): Open CASCADE Technology 8.0.2 with our program around it
/// (`tools/occt/`), for STEP, IGES and BREP, built by `tools/build-occt-linux.sh` (Ubuntu 22.04,
/// libstdc++ inside: 28 MB, 11 MB compressed). A program of its own since 8.0.2-2 (#175), shown as
/// 2.0; the versions up to 0.79.0 load the library of 8.0.2-1, which stays in the release. Today it
/// is 8.0.2-3, built on 24/12 from ed458e08, still shown as 2.0: no published version had 8.0.2-2.
#[cfg(not(windows))]
pub const OCCT: Option<Component> = Some(Component {
    kind: "occt",
    version: "8.0.2-3",
    file: crate::occt_engine::PROGRAM,
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/occt-linux-x64-8.0.2-3.tar.gz",
    archive: true,
    sha256: "2a692d949203077a8185afaf6fd228c9b05bc9535f238b0a7e6a4b30c34aec70",
    size: 11_226_727,
    shown: "2.0",
});

/// The same on Windows, built by `tools/build-occt-windows.ps1` (static C runtime, only system DLLs:
/// 8 MB compressed) on 26/12 from the same `tools/occt`.
#[cfg(windows)]
pub const OCCT: Option<Component> = Some(Component {
    kind: "occt",
    version: "8.0.2-3",
    file: crate::occt_engine::PROGRAM,
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/occt-windows-x64-8.0.2-3.tar.gz",
    archive: true,
    sha256: "460b95c2a9d643fdbf5e8268d5d2a56dd11515a0191664b2610b8dd6bf3adc0e",
    size: 7_886_584,
    shown: "2.0",
});

/// The PDF engine (#396, `pdf_engine.rs`): our program (`pdf-engine/`: PDFium first, hayro when
/// PDFium cannot open a file) with PDFium chromium/8206 of bblanchon/pdfium-binaries next to it and
/// LICENSES-PDF.txt, built by `tools/build-pdf-engine-linux.sh` (Ubuntu 22.04: 16 MB, 7 MB
/// compressed). Kind `pdf-engine`, not `pdf`: `remove_old` goes by the name's start, and fonts for
/// PDFs may come as an add-on of their own.
/// From engine 1.3 each engine has a name and a version of its own (Piero, 8/12/2026): a copy with
/// an older engine offers the update and `remove_old` drops its folder once the new one is there.
/// 8193-1 to 8193-4 were used and deleted from the release (Piero, 8/12), so never again. Today it
/// is 8206-6: PDFium chromium/8206 as 8206-1 (which has the fix of CVE-2026-153142, pdfium
/// 2a42d28da2, not in chromium/8193 of 8193-6), engine 1.7 with protocol 4: it takes the PDFs as
/// bytes, shuts itself in before it reads one (`pdf-engine/src/fence_linux.rs`), writes a PDF anew
/// with some of its pages, moved and turned (`pdf-engine/src/rewrite.rs`, #453), saying what of the
/// others may stay in it, and puts the text read by the OCR over the pages (`pdf-engine/src/ocr.rs`,
/// #507). Built on 1/1/2027 from 27b81a14, which its LICENSES-PDF.txt names. 8206-1 stays in the
/// release for 0.79.0, which showed it as 1.0, and 8206-5 for 0.80.0, as 1.1; an update is told by
/// the folder's name, not by this number.
#[cfg(all(feature = "pdf", not(windows)))]
pub const PDF: Option<Component> = Some(Component {
    kind: "pdf-engine",
    version: "8206-6",
    file: "eyecansee-pdf-engine",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/pdf-engine-linux-x64-8206-6.tar.gz",
    archive: true,
    sha256: "18b6c0564d96ca23ca50e446ca1032a75cac2460021560b8355e7b3878e94215",
    size: 7_324_207,
    shown: "1.2",
});

/// The engine on Windows, with pdfium.dll next to it, built on Windows 11 by
/// `tools/build-pdf-engine-windows.ps1`. Today it is 8206-6, the same as on Linux: PDFium
/// chromium/8206, engine 1.7. It takes the PDFs as bytes, so it works in its
/// box (`pdf_engine/appcontainer.rs`), and still shuts itself in before it reads one
/// (`pdf-engine/src/fence_windows.rs`); Japanese and Korean not in the PDF are drawn with the fonts
/// Windows has (`pdf-engine/src/fonts_windows.rs`). Built on 1/1/2027 from 27b81a14, which its
/// LICENSES-PDF.txt names.
#[cfg(all(feature = "pdf", windows))]
pub const PDF: Option<Component> = Some(Component {
    kind: "pdf-engine",
    version: "8206-6",
    file: "eyecansee-pdf-engine.exe",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/pdf-engine-windows-x64-8206-6.tar.gz",
    archive: true,
    sha256: "3ee63cf99e40944baf7041332010a49cc01c8e176fbb417499ab42bfbbfd7167",
    size: 7_439_592,
    shown: "1.2",
});

/// Without the feature `pdf` there is no PDF engine to offer.
#[cfg(not(feature = "pdf"))]
const PDF: Option<Component> = None;

/// The OCR engine (#507, `ocr_engine.rs`): Tesseract 5.5.6 with Leptonica 1.87.0 inside, one program
/// with `osd.traineddata`, which tells how a page is turned, and the licences next to it, built by
/// `tools/build-tesseract-linux.sh` (Ubuntu 22.04: 16 MB, 7 MB compressed). The languages are
/// downloaded apart.
#[cfg(not(windows))]
pub const OCR: Option<Component> = Some(Component {
    kind: "tesseract",
    version: "5.5.6-1",
    file: "tesseract",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/tesseract-linux-x64-5.5.6-1.tar.gz",
    archive: true,
    sha256: "955a953d5c759b51440d1140d2b39d18dec20a4ea7d847870dacb509e2a68523",
    size: 6_651_929,
    shown: "1.0",
});

/// The same on Windows, built on Windows 11 by `tools/build-tesseract-windows.ps1` (static C runtime,
/// only system DLLs, its texts in UTF-8: 15 MB, 6 MB compressed).
#[cfg(windows)]
pub const OCR: Option<Component> = Some(Component {
    kind: "tesseract",
    version: "5.5.6-1",
    file: "tesseract.exe",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/tesseract-windows-x64-5.5.6-1.tar.gz",
    archive: true,
    sha256: "f6c926c2eec465eb64971b1cb4fc1392187cf4e5b55b28aad147888b92478f51",
    size: 6_293_740,
    shown: "1.0",
});

/// The additional formats: ImageMagick, on Windows only (`magick_win.rs`, #389); elsewhere it
/// comes with the program.
#[cfg(not(all(windows, feature = "magick")))]
pub const MAGICK: Option<Component> = None;

#[cfg(all(windows, feature = "magick"))]
pub const MAGICK: Option<Component> = Some(MAGICK_WINDOWS);

/// ImageMagick 7.1.2-38 for Windows, the official build (`IM_VERSION` of
/// `.github/actions/windows-deps`), with the Microsoft runtime it needs, all in one folder
/// (`tools/magick-component.ps1`): MagickWand is the file looked for. Published in the release
/// "components" on 24/12/2026; 7.1.2-37-1, shown as "1.0", stays there for EyeCanSee 0.79.0.
/// Also in the tests elsewhere: its download is checked on Linux too
/// (`magick_component_unpacked_live`).
#[cfg(any(test, all(windows, feature = "magick")))]
pub(crate) const MAGICK_WINDOWS: Component = Component {
    kind: "magick",
    version: "7.1.2-38-1",
    file: "CORE_RL_MagickWand_.dll",
    url: "https://github.com/IoSonoPiero/eyecansee/releases/download/components/magick-windows-x64-7.1.2-38-1.tar.gz",
    archive: true,
    sha256: "5883d3ed791b04c2ac519ee7257a9a18b905a32ab31fcfb56c42ebbb18ce4964",
    size: 15_822_518,
    shown: "1.1",
};

/// Where components go: the app's data folder (`%LOCALAPPDATA%\eyecansee\components` on Windows,
/// `~/.local/share/eyecansee/components` on Linux, `~/.var/app/<id>/data/eyecansee/components` in
/// the Flatpak, whose `XDG_DATA_HOME` main.rs points at the host's for the trash).
pub fn dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = match std::env::var_os("FLATPAK_ID") {
        Some(id) => std::env::home_dir().map(|h| h.join(".var/app").join(id).join("data")),
        None => std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".local/share"))),
    };
    // The tests: a folder of their own, never the user's add-ons (`test_folders`).
    #[cfg(test)]
    let base = crate::test_folders::own("data").or(base);
    Some(base?.join(crate::test_copy::NAME).join(folder_name(cfg!(windows) && crate::update::packaged())))
}

/// The components' folder: its own for the Microsoft Store copy. A packaged app reads and writes
/// the real `%LOCALAPPDATA%\eyecansee\components` when the installer or the zip made it first (seen
/// on a PC with both), and the installer's uninstaller deletes that folder: the Store copy lost
/// its components with it. A folder of its own, made by the Store copy, goes to the package's
/// private place and away with the Store copy (decision of 15/11).
fn folder_name(store: bool) -> &'static str {
    if store { "components-store" } else { "components" }
}

fn folder(c: &Component) -> String {
    format!("{}-{}", c.kind, c.version)
}

pub fn path(c: &Component) -> Option<PathBuf> {
    Some(dir()?.join(folder(c)).join(c.file))
}

/// `c`'s file, when it is on the disk (audit 6/12 P.9: asked in five places, some at every
/// frame): once there, remembered; missing, looked for again after a component is installed or
/// a few seconds later (`Presence`).
pub fn on_disk(c: &Component) -> Option<PathBuf> {
    static KNOWN: std::sync::Mutex<Vec<(PathBuf, Presence)>> = std::sync::Mutex::new(Vec::new());
    let p = path(c)?;
    let mut known = KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let i = known.iter().position(|(k, _)| *k == p).unwrap_or_else(|| {
        known.push((p.clone(), Presence::new()));
        known.len() - 1
    });
    known[i].1.get(|| p.is_file()).then_some(p)
}

/// Downloads, checks and unpacks `c`, followed by `on`. Nothing is left in place of the file unless it
/// is complete and its SHA-256 matches; an older version stays until then.
pub fn install(c: &Component, on: &Download) -> Result<(), String> {
    let dir = dir().ok_or_else(|| said("download-no-data-folder", ""))?;
    // Counted before the download is said to have ended: what is asked then looks again.
    install_in(c, &dir, &crate::update::agent(), on).inspect(|()| {
        copies::mark();
        INSTALLED.fetch_add(1, Ordering::SeqCst);
    })
}

/// Components installed since the start (`install`): an add-on missing from the disk is looked
/// for again only after one more (`Presence`).
static INSTALLED: AtomicU64 = AtomicU64::new(0);

/// `c` taken as downloaded, for the tests of the whole app: a file where its own goes (not a
/// working one), and the disk looked at again, as after `install`. Used by the tests of the PDF pages and of Options > OCR.
#[cfg(test)]
pub(crate) fn pretend_installed(c: &Component) {
    let p = path(c).unwrap();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, b"not the real file").unwrap();
    INSTALLED.fetch_add(1, Ordering::SeqCst);
}

/// How long an add-on found missing is taken as missing, unless a component is installed here:
/// another window may download it meanwhile (#130, audit 8/12 C.3). A look at the disk every
/// 5 s weighs nothing.
const AGAIN: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether an add-on is on the disk, asked of the disk as little as possible (audit 6/12 C.10:
/// the menu bar asked at every frame while it was missing): once there it stays there; missing,
/// it is looked for again after a component is installed (`INSTALLED`) or after `AGAIN`.
pub(crate) struct Presence {
    found: std::sync::atomic::AtomicBool,
    /// Installed components counted, and when, the last time it was found missing.
    missing: std::sync::Mutex<Option<(u64, std::time::Instant)>>,
}

impl Presence {
    pub(crate) const fn new() -> Self {
        Presence { found: std::sync::atomic::AtomicBool::new(false), missing: std::sync::Mutex::new(None) }
    }

    /// There, by `look` when it must be looked for.
    pub(crate) fn get(&self, look: impl FnOnce() -> bool) -> bool {
        self.get_at(INSTALLED.load(Ordering::SeqCst), std::time::Instant::now(), look)
    }

    /// `get` with `installed` components so far, at `now`.
    fn get_at(&self, installed: u64, now: std::time::Instant, look: impl FnOnce() -> bool) -> bool {
        if self.found.load(Ordering::Relaxed) {
            return true;
        }
        let mut missing = self.missing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if missing.is_some_and(|(at, since)| at == installed && now.saturating_duration_since(since) < AGAIN) {
            return false;
        }
        let found = look();
        if found {
            self.found.store(true, Ordering::Relaxed);
        } else {
            *missing = Some((installed, now));
        }
        found
    }
}

/// `install` into the components' folder `dir`, downloading with `agent` (the tests pass their own).
fn install_in(c: &Component, dir: &Path, agent: &ureq::Agent, on: &Download) -> Result<(), String> {
    let what = format!("component {}", c.kind);
    std::fs::create_dir_all(dir).map_err(|e| dl::local(&what, &e))?;
    // One window at a time (#130): two downloads of the same component would share the folder
    // aside. The one waiting finds it there once the other is done; one that did not load here
    // (`broken`) is downloaded again all the same.
    let _lock = on.hold(&lock(dir, c.kind))?;
    if !broken(c.kind) && dir.join(folder(c)).join(c.file).is_file() {
        log!("component: {} already downloaded by another window", c.kind);
        return Ok(());
    }
    // Downloaded and unpacked aside, moved in only once complete and matching its SHA-256.
    let staging = staging(dir, c.kind);
    let gz = staging.with_extension("gz");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| dl::local(&what, &e))?;
    let r = fetch(&what, c.url, (c.size, c.sha256), agent, &gz, on).and_then(|()| unpack(c, &gz, &staging)).and_then(|()| on.place()).and_then(|()| {
        let target = dir.join(folder(c));
        let _ = std::fs::remove_dir_all(&target);
        crate::source::rename_patient(&staging, &target).map_err(|e| dl::local(&what, &e))?;
        remove_old(dir, c);
        mend(c.kind);
        Ok(())
    });
    let _ = std::fs::remove_file(&gz);
    let _ = std::fs::remove_dir_all(&staging);
    r
}

/// The checked download `gz` unpacked into `staging`.
fn unpack(c: &Component, gz: &Path, staging: &Path) -> Result<(), String> {
    let what = format!("component {}", c.kind);
    let file = std::fs::File::open(gz).map_err(|e| dl::local(&what, &e))?;
    let mut gz = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
    if c.archive {
        untar(&mut gz, staging, &what)?;
    } else {
        let mut out = std::fs::File::create(staging.join(c.file)).map_err(|e| dl::local(&what, &e))?;
        std::io::copy(&mut gz, &mut out).map_err(|e| dl::unpacked(&what, &e))?;
    }
    if !staging.join(c.file).is_file() {
        return Err(dl::damaged(&what, format_args!("{} is missing from the download", c.file)));
    }
    // A program (FFmpeg) must be executable; tar's modes are not kept by `untar`.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(staging.join(c.file), std::fs::Permissions::from_mode(0o755)).map_err(|e| dl::local(&what, &e))?;
    }
    Ok(())
}

/// The file held by one window at a time while it installs `kind` (`proc_lock`). When it cannot be
/// made the install goes on without it, as before #130.
pub(crate) fn lock(dir: &Path, kind: &str) -> PathBuf {
    dir.join(format!(".lock-{kind}"))
}

/// Where `kind` is unpacked before being moved in, one folder per component: with a single `.part`
/// the video engine and FFmpeg downloaded together emptied each other's folder (2026-10-29).
pub(crate) fn staging(dir: &Path, kind: &str) -> PathBuf {
    dir.join(format!(".part-{kind}"))
}

/// At start (`temp_file::remove_old_copies`, so no other copy of the app is downloading): what a
/// download stopped by closing the program left (`staging`, up to 68 MB), which only the next
/// download of the same component removed (audit 27/11, DC9). And on Windows what goes with an uninstaller
/// of another copy (`copies`).
pub(crate) fn remove_parts() {
    if let Some(dir) = dir() {
        if cfg!(windows) {
            copies::bring_back(&dir);
            copies::mark();
        }
        remove_parts_in(&dir);
    }
}

fn remove_parts_in(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".part-") {
            let p = entry.path();
            let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            log!("component: what a stopped download left removed: {name} {r:?}");
        }
    }
}

/// The other versions of `c` in `dir`, and what 0.59.0 left loose there (`libmpv-2.dll`).
fn remove_old(dir: &Path, c: &Component) {
    let keep = folder(c);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(c.kind) && name != keep {
            let p = entry.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
}

/// The plain files of a tar into `into`, by their bare name: no folders, no links, nothing
/// outside `into`. `what`: the component, for the log.
// ponytail: ustar names up to 100 bytes, no GNU long names; enough for our own archives
fn untar(tar: &mut impl Read, into: &Path, what: &str) -> Result<(), String> {
    let mut header = [0u8; 512];
    loop {
        tar.read_exact(&mut header).map_err(|e| dl::unpacked(what, &e))?;
        if header.iter().all(|&b| b == 0) {
            return Ok(()); // end of the archive
        }
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(&header[r]).trim_matches(|c| c == '\0' || c == ' ').to_string();
        let size = u64::from_str_radix(&text(124..136), 8).map_err(|e| dl::damaged(what, format_args!("tar: {e}")))?;
        let name = text(0..100);
        let name = name.trim_start_matches("./");
        let mut body = tar.take(size.div_ceil(512) * 512);
        // One plain part only: on Windows `C:x` has no slash, but `join` puts it outside `into`.
        let mut parts = Path::new(name).components();
        let bare = matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(_)), None));
        let plain = matches!(header[156], b'0' | 0) && bare && !name.contains(['/', '\\']);
        if plain {
            let mut out = std::fs::File::create(into.join(name)).map_err(|e| dl::local(what, &e))?;
            std::io::copy(&mut (&mut body).take(size), &mut out).map_err(|e| dl::unpacked(what, &e))?;
        }
        std::io::copy(&mut body, &mut std::io::sink()).map_err(|e| dl::unpacked(what, &e))?;
    }
}

/// `install` in a thread of its own; `repaint` when it ends.
pub fn start(c: Component, repaint: impl Fn() + Send + 'static) -> std::sync::Arc<Download> {
    // The tests that press a Download button never reach the network: the download fails at once
    // (the `*_live` tests call `install` directly).
    #[cfg(test)]
    let work = |_: &Download| Err("no downloads in tests".to_string());
    #[cfg(not(test))]
    let work = move |on: &Download| install(&c, on);
    begin(c.kind, work, repaint)
}

/// What the first-start window and Options > Add-ons show of an add-on (#212). The list is here,
/// not in the window: a new component appears in both without touching them.
#[derive(Clone, Copy)]
pub struct Addon {
    pub component: Component,
    /// Fluent ids: its name, and one plain line about what it is for.
    pub name: &'static str,
    pub about: &'static str,
    /// The picture of its row.
    pub icon: crate::icons::Icon,
    /// The system's own copy, which stands in for the download when it fits (`engine::Status`, the
    /// same rule as the red buttons); none where there is no such copy.
    pub system: Option<fn() -> crate::engine::Status>,
    /// Versions to choose from, for example two fonts of different size: none uses it yet.
    #[expect(dead_code, reason = "room for the PDF engine's fonts (#212); no add-on has variants yet")]
    pub variants: &'static [Variant],
}

/// One of the versions of an add-on to choose from (`Addon::variants`).
#[derive(Clone, Copy)]
#[expect(dead_code, reason = "no add-on has variants yet (#212)")]
pub struct Variant {
    /// Fluent id of its name.
    pub name: &'static str,
    pub component: Component,
}

/// The add-ons of this system, in the order they are shown.
pub fn addons() -> Vec<Addon> {
    addons_with(MAGICK)
}

/// The add-ons, with `magick` as the additional formats: `MAGICK` (none outside Windows), or its
/// Windows data in the tests elsewhere, to see the page as it is on Windows (#389).
pub(crate) fn addons_with(magick: Option<Component>) -> Vec<Addon> {
    use crate::icons::Icon;
    let addon = |component, name, about, icon, system| Addon { component, name, about, icon, system, variants: &[] };
    let (mpv, ffmpeg): (fn() -> _, fn() -> _) = (crate::mpv_load::status, crate::ffmpeg::status);
    [
        VIDEO.map(|c| addon(c, "addon-video", "addon-video-about", Icon::EngineVideo, Some(mpv))),
        FFMPEG.map(|c| addon(c, "addon-ffmpeg", "addon-ffmpeg-about", Icon::Convert, Some(ffmpeg))),
        OCCT.map(|c| addon(c, "addon-cad", "addon-cad-about", Icon::Model, None)),
        magick.map(|c| addon(c, "addon-magick", "addon-magick-about", Icon::Picture, None)),
        PDF.map(|c| addon(c, "addon-pdf", "addon-pdf-about", Icon::Pdf, None)),
        OCR.map(|c| addon(c, "addon-ocr", "addon-ocr-about", Icon::Ocr, None)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Where an add-on is on this computer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Have {
    /// Neither downloaded nor on the system: Download.
    Missing,
    /// An older version downloaded, which this EyeCanSee no longer uses: Update.
    Older,
    /// The version this EyeCanSee wants, downloaded.
    Downloaded,
    /// The system's copy, which fits: nothing to download (its version).
    OnSystem(String),
    /// None that can be used, and the Options say "the system's only": a download would not be
    /// used (the same text as the red buttons, `batch-video-system-only`).
    SystemOnly,
}

/// The add-ons downloaded that did not load in this run (audit 6/12 C.6: the additional formats
/// on Windows, a library removed by an antivirus): taken as missing, so that their download is
/// offered again, until they are downloaded again (`install`).
static BROKEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// The add-on `kind`, downloaded, did not load: missing until it is downloaded again.
pub(crate) fn broke(kind: &'static str) {
    let mut broken = BROKEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !broken.contains(&kind) {
        broken.push(kind);
    }
}

/// `broke` said so in this run, and it was not downloaded again since.
pub(crate) fn broken(kind: &str) -> bool {
    BROKEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&kind)
}

/// Downloaded again: tried anew.
fn mend(kind: &str) {
    BROKEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|k| *k != kind);
}

/// Where `a` is: downloaded, on the system, or missing.
pub fn have(a: &Addon) -> Have {
    let status = a.system.map(|f| f());
    match dir() {
        Some(d) => have_in(&d, &a.component, status),
        None => Have::Missing,
    }
}

fn have_in(dir: &Path, c: &Component, status: Option<crate::engine::Status>) -> Have {
    use crate::engine::{Source, Status};
    // One that did not load is offered again, as missing (C.6).
    if dir.join(folder(c)).join(c.file).is_file() && !broken(c.kind) {
        return Have::Downloaded;
    }
    match status {
        Some(Status::Ready(Source::System, v)) => Have::OnSystem(v),
        Some(Status::SystemOnly) => Have::SystemOnly,
        _ if older_in(dir, c) => Have::Older,
        _ => Have::Missing,
    }
}

/// Another version of `c` in `dir`, which `remove_old` deletes once this one is there.
/// The text id of a download button of `c` (the red buttons, the cards, Convert's): `download`,
/// or `update` when an older version of it is downloaded (Piero, 23/11/2026: "Update the video
/// engine", not "Download").
pub(crate) fn button_id<'a>(c: &Component, download: &'a str, update: &'a str) -> &'a str {
    dir().map_or(download, |d| button_id_in(&d, c, download, update))
}

fn button_id_in<'a>(dir: &Path, c: &Component, download: &'a str, update: &'a str) -> &'a str {
    if !dir.join(folder(c)).join(c.file).is_file() && older_in(dir, c) { update } else { download }
}

/// The add-ons with an older version downloaded and not the one wanted (`first_start::Updates`):
/// the kind, and `<kind>-<version>` of the version wanted. Reads the disk only.
pub(crate) fn updates(addons: &[Addon]) -> Vec<(&'static str, String)> {
    let Some(d) = dir() else { return Vec::new() };
    addons.iter().map(|a| a.component).filter(|c| !d.join(folder(c)).join(c.file).is_file() && older_in(&d, c)).map(|c| (c.kind, folder(&c))).collect()
}

fn older_in(dir: &Path, c: &Component) -> bool {
    let (keep, prefix) = (folder(c), format!("{}-", c.kind));
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with(&prefix) && name != keep && e.path().is_dir()
    })
}


#[cfg(test)]
mod tests {
    /// DC9 (audit 27/11): what a download stopped by closing the program left goes at the next
    /// start, files and folders; the components and anything else stay.
    #[test]
    fn dc9_what_a_stopped_download_left_goes_at_start() {
        let dir = std::env::temp_dir().join(format!("eyecansee-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in [".part-libmpv/libmpv.so.2", ".part-libmpv.gz", ".part-ffmpeg.gz", "libmpv-0.42.0-2/libmpv.so.2", "ffmpeg-8/ffmpeg", "part-x"] {
            std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        super::remove_parts_in(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, ["ffmpeg-8", "libmpv-0.42.0-2", "part-x"]);
    }

    /// MB2: the sizes of the add-ons written in the guide and in the pages of docs/ are the ones the
    /// program shows (`human::size`, the only function that writes a size), for the system the
    /// test runs on: the CI runs both. A component made again changes them here too.
    #[test]
    fn sizes_in_the_guide_are_the_ones_shown() {
        let (os, i18n) = (if cfg!(windows) { "Windows" } else { "Linux" }, crate::i18n::I18n::new);
        // The pages have a plain space where the program keeps number and unit together (CAC).
        let shown = |lang: &str, c: Option<super::Component>| crate::human::size(&i18n(lang), c.unwrap().size).replace(crate::human::NBSP, " ");
        let said = |lang: &str, c: Option<super::Component>, on: &str| format!("{} {on} {os}", shown(lang, c));
        for (page, text) in [("docs/features.md", include_str!("../docs/features.md")), ("docs/video-formats.md", include_str!("../docs/video-formats.md"))] {
            assert!(text.contains(&said("en", super::FFMPEG, "on")), "{page}: FFmpeg is {}", said("en", super::FFMPEG, "on"));
        }
        let engine = said("en", super::OCCT, "on");
        assert!(include_str!("../docs/help/en/formats.md").contains(&engine), "formats.md: the CAD engine is {engine}");
        let engine = said("it", super::OCCT, "su");
        assert!(include_str!("../docs/help/it/formats.md").contains(&engine), "it/formats.md: the CAD engine is {engine}");
        #[cfg(not(windows))]
        assert!(include_str!("../docs/download.md").contains(&format!("its video engine ({})", shown("en", super::VIDEO))));
    }

    /// Piero, 23/11/2026: with an older version downloaded, the buttons say Update, not Download;
    /// with none, or with the version wanted already there, Download (or nothing to do).
    #[test]
    fn button_says_update_over_an_older_version() {
        let c = super::Component { kind: "libmpv", version: "0.42.0-2", file: "libmpv.so.2", url: "", archive: true, sha256: "", size: 1, shown: "1.1" };
        let dir = std::env::temp_dir().join(format!("eyecansee-button-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let id = |d: &std::path::Path| super::button_id_in(d, &c, "download", "update");
        assert_eq!(id(&dir), "download");
        std::fs::create_dir_all(dir.join("libmpv-0.42.0")).unwrap();
        assert_eq!(id(&dir), "update");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit C.6: next to an Update button the line above it says the engine is there but older,
    /// not "downloaded once"; the same `button_id` picks it (`video.rs`, `cad_engine.rs`, `pdf_view.rs`).
    #[test]
    fn update_has_its_own_line() {
        for (lang, ftl, once) in [("en", include_str!("../locales/en.ftl"), "once"), ("it", include_str!("../locales/it.ftl"), "una volta")] {
            let text = |id: &str| ftl.lines().find_map(|l| l.strip_prefix(&format!("{id} = "))).map(str::to_owned);
            for (download, update) in [("video-component-ask", "video-component-ask-update"), ("cad-engine-ask", "cad-engine-ask-update"), ("pdf-engine-ask", "pdf-engine-ask-update")] {
                assert!(text(download).is_some(), "{lang}: {download}");
                let line = text(update).unwrap_or_else(|| panic!("{lang}: no {update}"));
                assert!(!line.contains(once) && line.contains("{ $size }"), "{lang}: {update} = {line}");
            }
        }
    }

    /// The rows of the first-start window and of Options > Add-ons: every add-on has a name and a
    /// line about it in the languages, and the sizes are those of the components.
    #[test]
    fn addons_named_and_sized() {
        let en = include_str!("../locales/en.ftl");
        for a in addons() {
            for id in [a.name, a.about] {
                assert!(en.lines().any(|l| l.starts_with(&format!("{id} ="))), "{id} missing in en.ftl");
            }
            assert!(a.component.size > 1_000_000, "{}", a.component.kind);
        }
        let kinds: Vec<_> = addons().iter().map(|a| a.component.kind).collect();
        let mut want = vec!["libmpv", "ffmpeg", "occt"];
        if cfg!(all(windows, feature = "magick")) {
            want.push("magick");
        }
        if cfg!(feature = "pdf") {
            want.push("pdf-engine");
        }
        if OCR.is_some() {
            want.push("tesseract");
        }
        assert_eq!(kinds, want);
    }

    #[test]
    fn have_by_what_is_on_disk_and_system() {
        use crate::engine::{Source, Status};
        let dir = scratch("have");
        let c = Component { kind: "thing", version: "2", file: "thing.so", url: "", archive: false, sha256: "", size: 1, shown: "1.0" };
        assert_eq!(have_in(dir.as_path(), &c, None), Have::Missing);
        assert_eq!(have_in(dir.as_path(), &c, Some(Status::Missing)), Have::Missing);
        let lacks = Status::Lacks { found: "8.1".into(), missing: "HEVC".into() };
        assert_eq!(have_in(dir.as_path(), &c, Some(lacks)), Have::Missing, "a system copy without the phones' codecs");
        assert_eq!(have_in(dir.as_path(), &c, Some(Status::Ready(Source::System, "8.1".into()))), Have::OnSystem("8.1".into()));
        assert_eq!(have_in(dir.as_path(), &c, Some(Status::SystemOnly)), Have::SystemOnly);
        // Another component whose name starts the same does not count, a file neither.
        std::fs::create_dir(dir.as_path().join("thingy-1")).unwrap();
        std::fs::write(dir.as_path().join("thing-1.gz"), "").unwrap();
        assert_eq!(have_in(dir.as_path(), &c, None), Have::Missing);
        std::fs::create_dir(dir.as_path().join("thing-1")).unwrap();
        assert_eq!(have_in(dir.as_path(), &c, None), Have::Older);
        std::fs::create_dir(dir.as_path().join("thing-2")).unwrap();
        std::fs::write(dir.as_path().join("thing-2/thing.so"), "").unwrap();
        assert_eq!(have_in(dir.as_path(), &c, Some(Status::Ready(Source::System, "8.1".into()))), Have::Downloaded);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// An add-on is downloaded only when its archive is the one named here: a size and a SHA-256
    /// left to be filled in would be found out by the user.
    #[test]
    fn every_archive_has_its_size_and_sha256() {
        for c in addons_with(Some(MAGICK_WINDOWS)).iter().map(|a| a.component).chain(OCR) {
            assert!(c.size > 0 && c.sha256.len() == 64 && c.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{}: {} bytes, SHA-256 {:?}", folder(&c), c.size, c.sha256);
            assert!(c.url.contains(c.version), "{}: {}", folder(&c), c.url);
        }
    }

    /// The PDF engine with the same number shown: a copy with
    /// an engine of before still gets the update, told by the folder's name.
    #[cfg(feature = "pdf")]
    #[test]
    fn the_pdf_engine_updated_by_its_name() {
        let c = PDF.unwrap();
        // An engine of before with the same number shown (a copy may still have 8193-1 or 8193-4).
        let old = Component { version: "8193-0", ..c };
        assert_eq!(c.shown, old.shown);
        assert_ne!(c.version, old.version);
        let dir = scratch("pdf-update");
        std::fs::create_dir_all(dir.as_path().join(folder(&old))).unwrap();
        std::fs::write(dir.as_path().join(folder(&old)).join(old.file), "").unwrap();
        assert_eq!(have_in(dir.as_path(), &c, None), Have::Older);
        assert_eq!(button_id_in(dir.as_path(), &c, "download", "update"), "update");
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::*;

    /// Audit 6/12 C.10: an add-on missing from the disk is looked for once, then again only after
    /// a component is installed; once there it is never looked for again.
    #[test]
    fn presence_asks_the_disk_as_little_as_possible() {
        let p = Presence::new();
        let looked = std::cell::Cell::new(0);
        let look = |there: bool| {
            looked.set(looked.get() + 1);
            there
        };
        let now = std::time::Instant::now();
        assert!(!p.get_at(0, now, || look(false)));
        assert!(!p.get_at(0, now, || look(false)));
        assert_eq!(looked.get(), 1, "missing: looked for once, not at every frame");
        assert!(!p.get_at(1, now, || look(false)));
        assert_eq!(looked.get(), 2, "looked for again after an install");
        assert!(p.get_at(2, now, || look(true)));
        assert!(p.get_at(2, now, || look(false)) && p.get_at(3, now, || look(false)));
        assert_eq!(looked.get(), 3, "there: never looked for again");
    }

    /// Audit 8/12 C.3: downloaded in another window (a process of its own, `INSTALLED` not
    /// counted here), a missing add-on is found once `AGAIN` has passed since it was looked for,
    /// not before.
    #[test]
    fn audit_8_12_c3_downloaded_in_another_window_found() {
        let p = Presence::new();
        let start = std::time::Instant::now();
        assert!(!p.get_at(0, start, || false));
        assert!(!p.get_at(0, start + AGAIN / 2, || true), "looked for again at once");
        assert!(p.get_at(0, start + AGAIN, || true), "not found once the other window downloaded it");
    }

    /// Audit 6/12 P.9: whether a component is on the disk, asked in one place, of the disk as
    /// little as possible: missing, it stays missing until a component is installed; then there,
    /// it stays there.
    #[test]
    fn on_disk_asked_again_only_after_an_install() {
        use crate::audit_family_1::own_folder;
        if own_folder("component::tests::on_disk_asked_again_only_after_an_install") {
            return;
        }
        let c = Component { kind: "p9-test", ..OCCT.unwrap() };
        let p = path(&c).unwrap();
        assert!(on_disk(&c).is_none());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"a library").unwrap();
        assert!(on_disk(&c).is_none(), "missing: not asked of the disk again at every call");
        INSTALLED.fetch_add(1, Ordering::SeqCst);
        assert_eq!(on_disk(&c), Some(p.clone()), "asked again after an install");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(on_disk(&c), Some(p), "there: remembered");
    }

    /// Audit 6/12 C.6: an add-on downloaded that did not load (`broke`) is missing, so its
    /// download is offered again (Options, the first-start window, the cards), until it is
    /// downloaded again.
    #[test]
    fn one_that_did_not_load_is_offered_again() {
        let dir = scratch("broken");
        // Served once each: the download, and the one again.
        let serve = || served("broken-c6", "lib.bin", false, gzip(|gz| gz.write_all(&[1; 100]).unwrap()), usize::MAX, std::time::Duration::ZERO);
        let c = serve();
        install_in(&c, &dir, &quick(), &Download::default()).unwrap();
        assert_eq!(have_in(&dir, &c, None), Have::Downloaded);
        broke(c.kind);
        assert!(broken(c.kind));
        assert_eq!(have_in(&dir, &c, None), Have::Missing, "offered again");
        install_in(&serve(), &dir, &quick(), &Download::default()).unwrap();
        assert!(!broken(c.kind), "downloaded again: tried anew");
        assert_eq!(have_in(&dir, &c, None), Have::Downloaded);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The Store copy has a folder of its own, which the installer's uninstaller does not delete.
    #[test]
    fn store_copy_folder_apart() {
        assert_eq!(folder_name(false), "components");
        assert_eq!(folder_name(true), "components-store");
    }

    #[test]
    fn old_versions_removed() {
        let dir = std::env::temp_dir().join(format!("eyecansee-components-{}", std::process::id()));
        for d in ["libmpv-1", "libmpv-2", "other-1"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("libmpv-2.dll"), b"0.59.0").unwrap();
        let c = Component { kind: "libmpv", version: "2", file: "x", url: "", archive: false, sha256: "", size: 0, shown: "1.0" };
        remove_old(&dir, &c);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["libmpv-2", "other-1"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Two components downloaded together never share where they are unpacked, and finishing one
    /// leaves the other's download alone.
    #[test]
    fn staging_per_component() {
        let dir = std::env::temp_dir().join(format!("eyecansee-staging-{}", std::process::id()));
        let video = Component { kind: "libmpv", version: "2", file: "x", url: "", archive: false, sha256: "", size: 0, shown: "1.0" };
        let ffmpeg = Component { kind: "ffmpeg", ..video };
        assert_ne!(staging(&dir, video.kind), staging(&dir, ffmpeg.kind));
        std::fs::create_dir_all(staging(&dir, ffmpeg.kind)).unwrap();
        remove_old(&dir, &video);
        assert!(staging(&dir, ffmpeg.kind).is_dir());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plain_files_from_tar() {
        let dir = std::env::temp_dir().join(format!("eyecansee-untar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src/sub")).unwrap();
        std::fs::write(dir.join("src/libx.so.2"), vec![7u8; 1000]).unwrap();
        std::fs::write(dir.join("src/sub/nested"), b"no").unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let tar = std::process::Command::new("tar").args(["-C", "src", "-cf", "-", "."]).current_dir(&dir).output().unwrap().stdout;
        untar(&mut &tar[..], &dir.join("out"), "test").unwrap();
        assert_eq!(std::fs::read(dir.join("out/libx.so.2")).unwrap(), vec![7u8; 1000]);
        assert!(!dir.join("out/nested").exists() && !dir.join("out/sub").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// One entry of a tar made by hand (ustar): `name`, its type (`b'0'` a file, `b'1'` a hard
    /// link, `b'2'` a link, `b'5'` a folder), where a link leads, and its body, padded to blocks.
    fn tar_entry(name: &str, kind: u8, link: &str, body: &[u8]) -> Vec<u8> {
        assert!(name.len() < 100 && link.len() < 100, "{name:?} does not fit a ustar header");
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
        header[156] = kind;
        header[157..157 + link.len()].copy_from_slice(link.as_bytes());
        header[257..263].copy_from_slice(b"ustar\0");
        let mut entry = header.to_vec();
        entry.extend(body);
        entry.resize(512 + body.len().div_ceil(512) * 512, 0);
        entry
    }

    /// The names in `dir`, in order.
    fn names_in(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// Audit 2.31 (17/11), `untar` with hostile entries: names that climb out (`../x`, `..`,
    /// `sub/../y`), an absolute path, a name with a backslash, a link, a hard link and a folder
    /// are all left out; nothing is written outside the folder, and the plain file after them
    /// (behind bodies longer than one block) is still read whole. A cut archive is an error.
    #[test]
    fn hostile_entries_of_a_tar_left_out() {
        // The absolute name below must fit a ustar header (99 bytes): a long TMPDIR would not.
        let base = if cfg!(unix) { std::path::PathBuf::from("/tmp") } else { std::env::temp_dir() };
        let dir = base.join(format!("eyecansee-untar-hostile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (beside, out) = (dir.join("a"), dir.join("a/out"));
        std::fs::create_dir_all(&out).unwrap();
        let absolute = beside.join("absolute.bin").to_string_lossy().into_owned();
        let mut tar = Vec::new();
        for name in ["../climbed.bin", "..", "sub/../below.bin", "./../dotted.bin", absolute.as_str(), "a\\b.bin"] {
            tar.extend(tar_entry(name, b'0', "", &[9u8; 700]));
        }
        tar.extend(tar_entry("link", b'2', "../climbed.bin", b""));
        tar.extend(tar_entry("hard", b'1', "../climbed.bin", b""));
        tar.extend(tar_entry("folder", b'5', "", b""));
        tar.extend(tar_entry("./libok.so", b'0', "", b"the plain file"));
        tar.extend([0u8; 1024]);
        let whole = super::untar(&mut &tar[..], &out, "test");
        let found = (names_in(&dir), names_in(&beside), names_in(&out));
        let plain = std::fs::read(out.join("libok.so")).ok();
        let cut = super::untar(&mut &tar[..512 + 300], &out, "test");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(whole, Ok(()));
        assert_eq!(found, (vec!["a".to_string()], vec!["out".to_string()], vec!["libok.so".to_string()]), "(above, beside, inside) the folder");
        assert_eq!(plain.as_deref(), Some(&b"the plain file"[..]));
        assert!(cut.is_err(), "a cut archive read as whole");
    }

    /// Audit 2.31 on Windows (UW): a name with a drive and no root (`C:x`) has no `/` or `\`, but
    /// `Path::join` puts it in the current folder of that drive, outside the folder of the add-on.
    /// It is left out like the other names that climb out. The file it would write is looked for
    /// where Windows puts it, and removed before the asserts.
    #[cfg(windows)]
    #[test]
    fn a_name_with_a_drive_of_a_tar_left_out() {
        let dir = std::env::temp_dir().join(format!("eyecansee-untar-drive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let drive = std::env::current_dir().unwrap().to_string_lossy().chars().next().unwrap();
        let name = format!("{drive}:eyecansee-untar-drive-{}.bin", std::process::id());
        let mut tar = tar_entry(&name, b'0', "", b"outside");
        tar.extend(tar_entry("libok.dll", b'0', "", b"the plain file"));
        tar.extend([0u8; 1024]);
        let whole = super::untar(&mut &tar[..], &dir, "test");
        let outside = std::path::Path::new(&name).exists();
        let _ = std::fs::remove_file(&name);
        let inside = names_in(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(whole, Ok(()));
        assert!(!outside, "{name} written outside the folder");
        assert_eq!(inside, vec!["libok.dll".to_string()]);
    }

    /// `cargo test component_live -- --ignored --nocapture` with `LOCALAPPDATA`/`XDG_DATA_HOME` on
    /// a temporary folder: downloads the real component.
    #[test]
    #[ignore = "downloads the real component"]
    fn component_live() {
        let Some(c) = VIDEO else { return };
        let done = Download::default();
        let t = std::time::Instant::now();
        install(&c, &done).unwrap();
        println!("{} bytes in {:?} to {:?}", done.done.load(Ordering::Relaxed), t.elapsed(), path(&c));
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        assert!(crate::mpv::available());
    }

    /// As `component_live`, for FFmpeg: downloaded, checked and made executable (not run).
    #[test]
    #[ignore = "downloads the real component"]
    fn ffmpeg_component_live() {
        let Some(c) = FFMPEG else { return };
        let done = Download::default();
        install(&c, &done).unwrap();
        let p = path(&c).unwrap();
        println!("{} bytes to {p:?}", done.done.load(Ordering::Relaxed));
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o111, 0o111);
        }
    }

    /// As `component_live`, for the CAD engine: downloaded, checked, and a STEP file read with it
    /// (`EYECANSEE_STEP_FILE`, if given).
    #[test]
    #[ignore = "downloads the real component"]
    fn occt_component_live() {
        if let Some(c) = OCCT {
            occt_installed(&c);
        }
    }

    /// The same before it is in the release "components": its archive `EYECANSEE_OCCT_COMPONENT`
    /// (`tools/build-occt-linux.sh`'s), served from this computer, is the one `OCCT` names.
    #[test]
    #[ignore = "needs the archive of the CAD engine"]
    fn occt_component_served_live() {
        let (c, gz) = (OCCT.expect("no CAD engine for this system"), crate::test_skip::needed("EYECANSEE_OCCT_COMPONENT"));
        let url = crate::update::tests::serve_once(std::fs::read(gz).unwrap(), usize::MAX, std::time::Duration::ZERO).leak();
        occt_installed(&Component { url, ..c });
    }

    fn occt_installed(c: &Component) {
        let done = Download::default();
        let t = std::time::Instant::now();
        install(c, &done).unwrap();
        println!("{} bytes in {:?} to {:?}", done.done.load(Ordering::Relaxed), t.elapsed(), path(c));
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        assert!(crate::occt::available());
        if let Ok(f) = std::env::var("EYECANSEE_STEP_FILE") {
            let m = crate::occt::read(&std::fs::read(&f).unwrap(), &f, &|_| None).unwrap();
            println!("{f}: {} triangles", m.tris.len());
        }
    }

    /// The OCR engine before it is in the release "components" (#507): its archive
    /// `EYECANSEE_OCR_COMPONENT` (`tools/build-tesseract-*`'s), served from this computer, is the
    /// one `OCR` names, and unpacks into all it needs: it tells of a blank page, with its own
    /// `osd.traineddata`, that it has too little text.
    #[test]
    #[ignore = "needs the archive of the OCR engine"]
    fn ocr_component_served_live() {
        let (c, gz) = (OCR.expect("no OCR engine for this system"), crate::test_skip::needed("EYECANSEE_OCR_COMPONENT"));
        let url = crate::update::tests::serve_once(std::fs::read(gz).unwrap(), usize::MAX, std::time::Duration::ZERO).leak();
        let (c, dir, done) = (Component { url, ..c }, scratch("ocr-live"), Download::default());
        install_in(&c, &dir, &quick(), &done).unwrap();
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        let into = dir.join(folder(&c));
        assert_eq!(listing(&into), ["LICENSES-TESSERACT.txt", "osd.traineddata", "pdf.ttf", c.file]);
        let blank = dir.join("blank.pgm");
        std::fs::write(&blank, [b"P5\n300 300\n255\n".as_slice(), &[255; 300 * 300]].concat()).unwrap();
        let run = std::process::Command::new(into.join(c.file)).args([&blank, Path::new("-"), Path::new("--tessdata-dir"), &into]).args(["--psm", "0"]).output().unwrap();
        let said = String::from_utf8_lossy(&run.stderr);
        assert!(said.contains("Too few characters"), "{said}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// As `component_live`, for the additional formats (ImageMagick, Windows, #389): downloaded,
    /// checked, loaded from the add-on's folder (run alone, before anything loads ImageMagick from
    /// elsewhere), a PNG turned into a MIFF and read back through its coders, and every file of
    /// `EYECANSEE_MAGICK_FILES` (a folder: `notes/test-files/formati`) opened.
    /// The additional formats as published, on any system: downloaded into a temporary folder,
    /// size and SHA-256 checked (`fetch`), unpacked (`untar`), with the libraries and the coders
    /// of PSD, XCF and DPX there. Loading them is `magick_component_live`, on Windows.
    #[test]
    #[ignore = "downloads the real component"]
    fn magick_component_unpacked_live() {
        let c = MAGICK_WINDOWS;
        let (dir, done) = (scratch("magick-live"), Download::default());
        install_in(&c, &dir, &crate::update::agent(), &done).unwrap();
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        let into = dir.join(folder(&c));
        let count = std::fs::read_dir(&into).unwrap().count();
        println!("{count} files in {into:?}");
        for f in ["CORE_RL_MagickWand_.dll", "CORE_RL_MagickCore_.dll", "IM_MOD_RL_xcf_.dll", "IM_MOD_RL_psd_.dll", "IM_MOD_RL_dpx_.dll"] {
            assert!(into.join(f).is_file(), "{f} missing");
        }
        assert!(!into.join("mfc140u.dll").exists(), "made without mfc140u.dll");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The PDF engine as built here, before it is in the release "components" (#396): the archive
    /// `EYECANSEE_PDF_COMPONENT` (`tools/build-pdf-engine-linux.sh`'s) is the one `PDF` names (size
    /// and SHA-256) and unpacks as a download would (`unpack`): the engine, executable, with PDFium
    /// and the licences next to it. Starting it is `tools/test-copy/install-pdf-engine.sh`'s check.
    #[cfg(feature = "pdf")]
    #[test]
    #[ignore = "needs the archive of the PDF engine"]
    fn pdf_component_unpacked_live() {
        let (c, gz) = (PDF.expect("no PDF engine on this system"), crate::test_skip::needed("EYECANSEE_PDF_COMPONENT"));
        let bytes = std::fs::read(&gz).unwrap();
        assert_eq!(bytes.len() as u64, c.size);
        let sha: String = ring::digest::digest(&ring::digest::SHA256, &bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(sha, c.sha256);
        let into = scratch("pdf-unpacked");
        unpack(&c, Path::new(&gz), &into).unwrap();
        let want = if cfg!(windows) { ["LICENSES-PDF.txt", "eyecansee-pdf-engine.exe", "pdfium.dll"] } else { ["LICENSES-PDF.txt", "eyecansee-pdf-engine", "libpdfium.so"] };
        assert_eq!(listing(&into), want);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(into.join(c.file)).unwrap().permissions().mode() & 0o111, 0o111);
        }
        std::fs::remove_dir_all(&into).unwrap();
    }

    /// The PDF engine as published, as the user gets it: downloaded, checked, unpacked, and a PDF
    /// counted and drawn with it, in the tests' own folder (`dir`). With the folder of an older engine
    /// in `EYECANSEE_PDF_ENGINE_FOLDER` (`…/pdf-engine-8193-5`), copied there first, as an update: offered
    /// as one, and the older folder gone after it.
    #[cfg(feature = "pdf")]
    #[test]
    #[ignore = "downloads the real component"]
    fn pdf_component_live() {
        let Some(c) = PDF else { return };
        let (dir, done) = (dir().unwrap(), Download::default());
        if let Some(old) = std::env::var_os("EYECANSEE_PDF_ENGINE_FOLDER").map(PathBuf::from) {
            let to = dir.join(old.file_name().unwrap());
            std::fs::create_dir_all(&to).unwrap();
            for f in std::fs::read_dir(&old).unwrap().map(|f| f.unwrap().path()) {
                std::fs::copy(&f, to.join(f.file_name().unwrap())).unwrap();
            }
        }
        // Without the lock's file.
        let folders = || std::fs::read_dir(&dir).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.starts_with(c.kind)).collect::<Vec<_>>();
        let before = folders();
        assert_eq!(have_in(&dir, &c, None), if before.is_empty() { Have::Missing } else { Have::Older }, "{before:?}");
        install(&c, &done).unwrap();
        println!("{} bytes, from {before:?} to {:?}", done.done.load(Ordering::Relaxed), folders());
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        assert_eq!(have_in(&dir, &c, None), Have::Downloaded);
        assert_eq!(folders(), [folder(&c)], "the older engine left there");
        let pdf = scratch("pdf-live").join("three.pdf");
        std::fs::write(&pdf, three_pages()).unwrap();
        assert_eq!(crate::pdf_engine::page_count(&pdf), Ok(3));
        assert_eq!(crate::pdf_engine::render(&pdf, 0, 256).unwrap().height(), 256);
        assert!(!crate::pdf_engine::known_unsafe());
        std::fs::remove_dir_all(pdf.parent().unwrap()).unwrap();
    }

    /// Three empty pages (no cross-reference table: the engine finds the objects).
    #[cfg(feature = "pdf")]
    fn three_pages() -> String {
        let pages: String = (3..6).map(|i| format!("{i} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>\nendobj\n")).collect();
        format!("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>\nendobj\n{pages}trailer\n<< /Root 1 0 R >>\n%%EOF\n")
    }

    #[cfg(all(windows, feature = "magick"))]
    #[test]
    #[ignore = "downloads the real component"]
    fn magick_component_live() {
        let Some(c) = MAGICK else { return };
        let done = Download::default();
        install(&c, &done).unwrap();
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        assert!(crate::decode::magick_present(), "loaded from {:?}", path(&c));
        crate::decode::magick_init().unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(8, 6).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let wand = magick_rust::MagickWand::new();
        wand.read_image_blob(&png).unwrap();
        let miff = wand.write_image_blob("miff").unwrap();
        assert_eq!(crate::decode::decode_full(&miff, "a.miff").unwrap().width(), 8);
        let Some(dir) = std::env::var_os("EYECANSEE_MAGICK_FILES") else { return };
        let mut failed = Vec::new();
        for f in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
            let name = f.to_string_lossy().into_owned();
            if crate::decode::is_magick(&name) {
                let r = crate::decode::decode_full(&std::fs::read(&f).unwrap(), &name);
                println!("{name}: {:?}", r.as_ref().map(|i| (i.width(), i.height())));
                if r.is_err() {
                    failed.push(name);
                }
            }
        }
        assert!(failed.is_empty(), "not opened: {failed:?}");
    }

    /// A components' folder of its own for one test, in the temporary folder: never the real one.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-component-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A component served once from 127.0.0.1 (`update::tests::serve_once`).
    fn served(kind: &'static str, file: &'static str, archive: bool, body: Vec<u8>, sent: usize, hold: std::time::Duration) -> Component {
        let sha256: String = ring::digest::digest(&ring::digest::SHA256, &body).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        let size = body.len() as u64;
        let url = crate::update::tests::serve_once(body, sent, hold).leak();
        Component { kind, version: "1", file, url, archive, sha256: sha256.leak(), size, shown: "1.0" }
    }

    fn gzip(fill: impl FnOnce(&mut dyn std::io::Write)) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        fill(&mut gz);
        gz.finish().unwrap()
    }

    fn quick() -> ureq::Agent {
        crate::update::agent_with(crate::test_wait::limit(60))
    }

    /// What is in `dir`, sorted, but the locks of the installs (`lock`, #130), which stay.
    fn listing(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| !n.starts_with(".lock-")).collect();
        v.sort();
        v
    }

    /// A good download, a plain file and an archive: unpacked in its folder, nothing else left.
    #[test]
    fn installed_when_good() {
        let dir = scratch("good");
        let c = served("plain", "lib.bin", false, gzip(|gz| gz.write_all(&[3; 5000]).unwrap()), usize::MAX, std::time::Duration::ZERO);
        let done = Download::default();
        install_in(&c, &dir, &quick(), &done).unwrap();
        assert_eq!(done.done.load(Ordering::Relaxed), c.size);
        assert_eq!(std::fs::read(dir.join("plain-1/lib.bin")).unwrap(), vec![3; 5000]);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/prog"), b"program").unwrap();
        std::fs::write(dir.join("src/libx.so"), b"library").unwrap();
        let tar = std::process::Command::new("tar").args(["-C", "src", "-cf", "-", "prog", "libx.so"]).current_dir(&dir).output().unwrap().stdout;
        std::fs::remove_dir_all(dir.join("src")).unwrap();
        let c = served("tarred", "prog", true, gzip(|gz| gz.write_all(&tar).unwrap()), usize::MAX, std::time::Duration::ZERO);
        install_in(&c, &dir, &quick(), &Download::default()).unwrap();
        assert_eq!(listing(&dir), ["plain-1", "tarred-1"]);
        assert_eq!(listing(&dir.join("tarred-1")), ["libx.so", "prog"]);
        assert_eq!(std::fs::read(dir.join("tarred-1/prog")).unwrap(), b"program");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("tarred-1/prog")).unwrap().permissions().mode() & 0o111, 0o111);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #130: a component another window installed meanwhile is not downloaded again (the server
    /// here would refuse: nothing is served).
    #[test]
    fn installed_by_another_window_meanwhile() {
        let dir = scratch("other-window");
        let c = Component { kind: "plain", version: "1", file: "lib.bin", url: "http://127.0.0.1:9/nothing.gz", archive: false, sha256: "00", size: 1, shown: "1.0" };
        std::fs::create_dir_all(dir.join("plain-1")).unwrap();
        std::fs::write(dir.join("plain-1/lib.bin"), b"theirs").unwrap();
        install_in(&c, &dir, &quick(), &Download::default()).unwrap();
        assert_eq!(std::fs::read(dir.join("plain-1/lib.bin")).unwrap(), b"theirs");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Cancel half way: the download ends at once, also while the server is silent; nothing of it is left,
    /// the older version is as it was, byte for byte, and the connection is closed, so that the rest is
    /// not sent for nobody. A new try then goes well, and takes the older one's place.
    #[test]
    fn cancelled_half_way() {
        let dir = scratch("cancelled");
        let old = dir.join("thing-0/lib.bin");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"the version of before").unwrap();
        // Long past what the two ends of a connection keep for each other.
        let length = 64 << 20;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/thing.gz", listener.local_addr().unwrap()).leak();
        let (go, gate) = std::sync::mpsc::channel::<()>();
        let (told, closed) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::Write;
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n").and_then(|()| s.write_all(&[7; 100_000])).unwrap();
            gate.recv().unwrap();
            // In pieces: Windows takes all of one large write, whoever is at the other end.
            let piece = [7; 1 << 16];
            let _ = told.send((0..length / piece.len()).any(|_| s.write_all(&piece).is_err()));
        });
        let c = Component { kind: "thing", version: "1", file: "lib.bin", url, archive: false, sha256: "00", size: length as u64, shown: "1.0" };
        let on = std::sync::Arc::new(Download::default());
        let work = {
            let (on, dir) = (on.clone(), dir.clone());
            std::thread::spawn(move || install_in(&c, &dir, &quick(), &on))
        };
        let wait = crate::test_wait::Wait::new();
        wait.until("the first bytes", || on.done.load(Ordering::Relaxed) == 100_000);
        assert!(staging(&dir, "thing").exists(), "nothing aside half way");
        assert!(on.cancel());
        assert_eq!(work.join().unwrap(), Err(download::CANCELLED.to_string()));
        assert_eq!(listing(&dir), ["thing-0"]);
        assert_eq!(std::fs::read(&old).unwrap(), b"the version of before");
        go.send(()).unwrap();
        assert_eq!(closed.recv_timeout(crate::test_wait::limit(60)), Ok(true), "the rest was taken all the same");

        let c = served("thing", "lib.bin", false, gzip(|gz| gz.write_all(b"the new one").unwrap()), usize::MAX, std::time::Duration::ZERO);
        install_in(&c, &dir, &quick(), &Download::default()).unwrap();
        assert_eq!((listing(&dir), std::fs::read(dir.join("thing-1/lib.bin")).unwrap()), (vec!["thing-1".to_string()], b"the new one".to_vec()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Cancel while it waits for another window's download: it ends without waiting for it.
    #[test]
    fn cancelled_while_it_waits() {
        let dir = scratch("cancelled-waits");
        let held = crate::proc_lock::hold(&lock(&dir, "thing")).unwrap();
        let c = Component { kind: "thing", version: "1", file: "lib.bin", url: "http://127.0.0.1:9/nothing.gz", archive: false, sha256: "00", size: 1, shown: "1.0" };
        let on = Download::default();
        assert!(on.cancel());
        assert_eq!(install_in(&c, &dir, &quick(), &on), Err(download::CANCELLED.to_string()));
        drop(held);
        assert!(listing(&dir).is_empty(), "{:?}", listing(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Cancel and the files going in their place are one or the other, never half: the first of the two
    /// wins. One cancelled is not given back to who starts it again.
    #[test]
    fn cancelled_or_in_its_place() {
        let (stopped, placed) = (Download::default(), Download::default());
        assert!(stopped.cancel() && stopped.cancel() && stopped.place().is_err());
        assert!(placed.place().is_ok() && !placed.cancel() && placed.place().is_ok());
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let first = begin("cancelled-again", move |_| wait.recv().map_err(|e| e.to_string()), || {});
        assert!(first.cancel());
        let again = begin("cancelled-again", |_| Ok(()), || {});
        assert!(!std::sync::Arc::ptr_eq(&first, &again));
        go.send(()).unwrap();
        crate::test_wait::Wait::new().until("the end of both", || [&first, &again].iter().all(|d| d.result.lock().unwrap().is_some()));
    }

    /// A download longer than the size written for the component stops there, and nothing is left.
    #[test]
    fn larger_than_expected() {
        let dir = scratch("larger");
        let mut c = served("larger", "lib.bin", false, gzip(|gz| gz.write_all(&[3; 5000]).unwrap()), usize::MAX, std::time::Duration::ZERO);
        c.size -= 1;
        let r = install_in(&c, &dir, &quick(), &Download::default());
        // Said in the user's language (audit 2.30, Q30), as the windows show it.
        // The precise case in the log, "the file arrived damaged" for the user (componenti 14).
        assert_eq!(r.map_err(|e| crate::update::error_detail(&crate::i18n::I18n::new("it"), &e)), Err("il file è arrivato rovinato.".into()));
        assert!(listing(&dir).is_empty(), "{:?}", listing(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Audit 2.15 (b): as `update::tests::audit_2_15_stalled_body`, for a component: the server
    /// sends the headers and the first 100 kB of a gzip of 1 MB, then nothing more, with the
    /// connection open. `install` ends with an error once no byte has come for the stall time
    /// (here 1 s), and leaves nothing.
    #[test]
    fn audit_2_15_stalled_component() {
        use std::time::Duration;
        let dir = scratch("stalled");
        // Bytes that do not compress, so that the gzip is about as long as they are.
        let mut x = 1u32;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .take(1 << 20)
        .collect();
        let c = served("audit-stalled", "noise.bin", false, gzip(|gz| gz.write_all(&noise).unwrap()), 100_000, Duration::from_secs(3600));
        let (tx, rx) = std::sync::mpsc::channel();
        let (to, started) = (dir.clone(), std::time::Instant::now());
        std::thread::spawn(move || tx.send(install_in(&c, &to, &crate::update::agent_with(Duration::from_secs(1)), &Download::default())));
        // The server stays silent for an hour: whatever comes comes from the stall time.
        let r = rx.recv_timeout(crate::test_wait::limit(60));
        let elapsed = started.elapsed();
        let left = listing(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r, Ok(Err(crate::update::STALLED.into())), "after {elapsed:.1?}");
        assert!(left.is_empty(), "{left:?}");
    }

    /// Audit 2.15 (c): a download that is not the file expected (its SHA-256 differs) is refused
    /// before it is unpacked. Here 64 kB of gzip that hold 64 MB of zeros, with the right size and a
    /// wrong SHA-256: nothing may be unpacked. A thread watches the unpacked file meanwhile.
    #[test]
    fn audit_2_15_unpacked_before_sha() {
        use std::sync::atomic::AtomicBool;
        const UNPACKED: u64 = 64 << 20;
        let dir = scratch("bomb");
        let zeros = vec![0u8; 1 << 20];
        let body = gzip(|gz| (0..UNPACKED >> 20).for_each(|_| gz.write_all(&zeros).unwrap()));
        let c = Component { sha256: "00", ..served("audit-bomb", "zeros.bin", false, body, usize::MAX, std::time::Duration::ZERO) };
        let unpacked = staging(&dir, c.kind).join(c.file);
        let (stop, peak) = (std::sync::Arc::new(AtomicBool::new(false)), std::sync::Arc::new(AtomicU64::new(0)));
        let watch = {
            let (stop, peak) = (stop.clone(), peak.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    peak.fetch_max(std::fs::metadata(&unpacked).map_or(0, |m| m.len()), Ordering::Relaxed);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            })
        };
        let r = install_in(&c, &dir, &quick(), &Download::default());
        stop.store(true, Ordering::Relaxed);
        watch.join().unwrap();
        let peak = peak.load(Ordering::Relaxed);
        let left = listing(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let said = r.map_err(|e| crate::update::error_detail(&crate::i18n::I18n::new("it"), &e));
        assert_eq!(said, Err("il file è arrivato rovinato.".into()));
        assert_eq!(peak, 0, "bytes unpacked before the SHA-256 was compared");
        assert!(left.is_empty(), "{left:?}");
    }

    /// Audit 2.30 (Q30): an archive without the component's file, one whose header is damaged and
    /// one cut short are said in the user's language; they were "lib.bin missing from the download"
    /// and "tar: invalid digit found in string" under "Scaricamento non riuscito:". The same words
    /// for all, the precise case in the log (componenti 14).
    #[test]
    fn q30_bad_archives_said() {
        let it = crate::i18n::I18n::new("it");
        let mut damaged = vec![0u8; 512];
        damaged[..5].copy_from_slice(b"x.bin");
        damaged[124..126].copy_from_slice(b"zz");
        let mut cut = vec![0u8; 512];
        cut[..7].copy_from_slice(b"lib.bin");
        cut[124..135].copy_from_slice(b"00000001750");
        cut[156] = b'0';
        for (name, tar) in [("empty", vec![0u8; 1024]), ("damaged", damaged), ("cut", cut)] {
            let dir = scratch(name);
            let c = served(name, "lib.bin", true, gzip(|gz| gz.write_all(&tar).unwrap()), usize::MAX, std::time::Duration::ZERO);
            let r = install_in(&c, &dir, &quick(), &Download::default());
            std::fs::remove_dir_all(dir).unwrap();
            assert_eq!(r.map_err(|e| crate::update::error_detail(&it, &e)), Err("il file è arrivato rovinato.".to_string()), "{name}");
        }
    }

    /// Audit 2.9 (b): a second start of an add-on whose download is under way gives that download
    /// back, and the work runs once; once it has ended, a start is a new download (to try again
    /// after an error). Before, the second one removed the folder the first one was unpacking into.
    #[test]
    fn audit_2_9_one_download_of_an_add_on_at_a_time() {
        use std::sync::atomic::AtomicU32;
        let runs = std::sync::Arc::new(AtomicU32::new(0));
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let counted = |wait: Option<std::sync::mpsc::Receiver<()>>| {
            let runs = runs.clone();
            move |_: &Download| {
                runs.fetch_add(1, Ordering::SeqCst);
                if let Some(w) = wait {
                    let _ = w.recv();
                }
                Err("stopped by the test".to_string())
            }
        };
        let kind = "audit-2-9-add-on";
        let first = begin(kind, counted(Some(wait)), || {});
        let again = begin(kind, counted(None), || {});
        let other = begin("audit-2-9-other", counted(None), || {});
        let same = std::sync::Arc::ptr_eq(&first, &again);
        go.send(()).unwrap();
        let wait = crate::test_wait::Wait::new();
        let ended = |d: &Download| d.result.lock().unwrap().is_some();
        while !(ended(&first) && ended(&again) && ended(&other)) {
            wait.check(|| "the end of the downloads".into());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let after = begin(kind, counted(None), || {});
        while !ended(&after) {
            wait.check(|| "the end of the new download".into());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(same, "a second download of the same add-on started");
        assert!(!std::sync::Arc::ptr_eq(&first, &after), "an ended download given back");
        assert_eq!(runs.load(Ordering::SeqCst), 3, "the first, the other add-on, the one after");
    }
}
