//! ImageMagick on Windows as an add-on, "Additional formats" (#389): the zip, the installer and
//! the Store package no longer carry it. The program is linked to its two main libraries with
//! delayed loading (`/DELAYLOAD`, `build.rs`), so it starts without them; they are loaded here,
//! from the downloaded component (`component::MAGICK`), when the first file needs them, before
//! the first call into ImageMagick, which only `decode::magick_init` makes. A call made
//! without them would close the program (the delayed loading's exception), never an error.
//! Tried in the Windows VM on 6/12/2026 with the zip, the installer and the Store package: XCF,
//! PSB and DPX opened once the add-on was downloaded, and every library of ImageMagick, its coders
//! and the Microsoft runtime came from the add-on's folder, none from the ImageMagick installed in
//! the VM.
//! C.6 (6/12 evening, written on Linux, [Unverified] on Windows): a folder that does not load
//! is let go and offered for download again.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The two libraries the program is linked to (`vendor/magick_rust/build.rs`), loaded late.
const MAIN: [&str; 2] = ["CORE_RL_MagickCore_.dll", "CORE_RL_MagickWand_.dll"];

/// Where ImageMagick is: `EYECANSEE_MAGICK` (the folder of an installed ImageMagick, to try a
/// build), otherwise the downloaded component; in the tests, without either, the ImageMagick the
/// build was linked to (`IMAGE_MAGICK_DIR`, set on the build computer and on GitHub Actions). Only a folder
/// with MagickWand in it.
fn folder() -> Option<PathBuf> {
    let has = |d: &PathBuf| d.join(MAIN[1]).is_file();
    let given = std::env::var_os("EYECANSEE_MAGICK").map(PathBuf::from).filter(has);
    let downloaded = || crate::component::MAGICK.and_then(|c| crate::component::on_disk(&c)).and_then(|p| p.parent().map(Path::to_path_buf)).filter(has);
    let linked = || std::env::var_os("IMAGE_MAGICK_DIR").filter(|_| cfg!(test)).map(PathBuf::from).filter(has);
    given.or_else(downloaded).or_else(linked)
}

/// A folder that did not load (audit 6/12 C.6): the add-on counts as missing, and its download
/// is offered again, until it is downloaded again (`component::broken`).
fn broken() -> bool {
    crate::component::MAGICK.is_some_and(|c| crate::component::broken(c.kind))
}

/// The add-on is on the disk (or given by `EYECANSEE_MAGICK`) and did not fail to load: once
/// found, remembered; missing, looked for again only after a download (`component::Presence`).
/// Nothing is loaded (`load`).
pub(crate) fn found() -> bool {
    static THERE: crate::component::Presence = crate::component::Presence::new();
    THERE.get(|| folder().is_some()) && !broken()
}

/// ImageMagick loaded, ready to be called: once, when the first file needs it (`magick_init`),
/// never at start. A folder that does not load is said in the log, its libraries are let go (so
/// a new download can replace them), and it counts as missing (`MAGICK_MISSING`): the files
/// offer the download again, which tries anew once it arrives (C.6; before, the error stayed
/// until the program started anew, and nothing offered the download).
pub(crate) fn load() -> Result<(), String> {
    static LOADED: OnceLock<()> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    if LOADED.get().is_some() {
        return Ok(());
    }
    // Two thumbnails asking at once load it once.
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if LOADED.get().is_some() {
        return Ok(());
    }
    let missing = || -> Result<(), String> { Err(crate::decode::MAGICK_MISSING.into()) };
    let Some(dir) = folder().filter(|_| !broken()) else { return missing() };
    match open(&dir) {
        Ok(()) => {
            log!("ImageMagick: loaded from {}", dir.display());
            LOADED.get_or_init(|| ());
            Ok(())
        }
        Err(e) => {
            log!("ImageMagick: ERROR {e}; offered for download again");
            if let Some(c) = crate::component::MAGICK {
                crate::component::broke(c.kind);
            }
            missing()
        }
    }
}

/// Loads every library of ImageMagick in `dir` by its full path, the two main ones last, and
/// points ImageMagick at its coders and settings there. A library already loaded is the one
/// Windows gives to whoever asks for its name later: the delayed loading of the program's
/// imports and the coders' own imports find these, not a copy elsewhere.
/// Kept only once all of them loaded: on an error they are let go, so that their files are not
/// held and a new download can replace the folder.
fn open(dir: &Path) -> Result<(), String> {
    let mut libs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("CORE_RL_") && n.ends_with(".dll") && !MAIN.contains(&n)))
        .collect();
    libs.sort();
    let mut held = Vec::new();
    for p in &libs {
        match hold(p) {
            Ok(lib) => held.push(lib),
            // A delegate library that does not load only matters to its coders: said, not fatal.
            Err(e) => log!("ImageMagick: {e}"),
        }
    }
    for name in MAIN {
        // On an error `held` is dropped: every library loaded so far is let go.
        held.push(hold(&dir.join(name))?);
    }
    coders_in(dir);
    // Never unloaded: the program keeps calling into them.
    held.into_iter().for_each(std::mem::forget);
    Ok(())
}

/// `path` loaded, its own imports looked for beside it first (`LOAD_WITH_ALTERED_SEARCH_PATH`),
/// not beside the exe, where an older EyeCanSee updated by the zip may have left its own.
fn hold(path: &Path) -> Result<libloading::os::windows::Library, String> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    // SAFETY: ImageMagick's libraries, checked by SHA-256 when downloaded (or given on purpose by
    // `EYECANSEE_MAGICK`); loading them runs only their start-up code, and nothing of them is
    // called before all are loaded (`open`).
    unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|e| format!("{}: {e}", path.display()))
}

/// ImageMagick's own places, set before it starts (`magick_init`): without them it looks for its
/// coders where the registry of an installed ImageMagick says. The component is flat, all in one
/// folder (`component::untar` keeps no folders); an installed ImageMagick has `modules\coders`
/// and `modules\filters`. Always ours: another ImageMagick's coders would not fit these libraries.
fn coders_in(dir: &Path) {
    let sub = |s: &str| if dir.join(s).is_dir() { dir.join(s) } else { dir.to_path_buf() };
    for (var, place) in [("MAGICK_CODER_MODULE_PATH", sub("modules/coders")), ("MAGICK_CODER_FILTER_PATH", sub("modules/filters")), ("MAGICK_CONFIGURE_PATH", dir.to_path_buf())] {
        // SAFETY: before ImageMagick starts, under `load`'s lock; no other code of ours reads these.
        unsafe { std::env::set_var(var, &place) };
    }
}
