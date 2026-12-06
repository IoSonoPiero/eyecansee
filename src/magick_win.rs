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

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The two libraries the program is linked to (`vendor/magick_rust/build.rs`), loaded late.
const MAIN: [&str; 2] = ["CORE_RL_MagickCore_.dll", "CORE_RL_MagickWand_.dll"];

/// Where ImageMagick is: `EYECANSEE_MAGICK` (the folder of an installed ImageMagick, to try a
/// build), otherwise the downloaded component; in the tests, without either, the ImageMagick the
/// build was linked to (`IMAGE_MAGICK_DIR`, set in winvm and on GitHub Actions). Only a folder
/// with MagickWand in it.
fn folder() -> Option<PathBuf> {
    let has = |d: &PathBuf| d.join(MAIN[1]).is_file();
    let given = std::env::var_os("EYECANSEE_MAGICK").map(PathBuf::from).filter(has);
    let downloaded = || crate::component::MAGICK.and_then(|c| crate::component::on_disk(&c)).and_then(|p| p.parent().map(Path::to_path_buf)).filter(has);
    let linked = || std::env::var_os("IMAGE_MAGICK_DIR").filter(|_| cfg!(test)).map(PathBuf::from).filter(has);
    given.or_else(downloaded).or_else(linked)
}

/// The add-on is on the disk (or given by `EYECANSEE_MAGICK`): once found, remembered; missing,
/// looked for again only after a download (`component::Presence`). Nothing is loaded (`load`).
pub(crate) fn found() -> bool {
    static THERE: crate::component::Presence = crate::component::Presence::new();
    THERE.get(|| folder().is_some())
}

/// ImageMagick loaded, ready to be called: once, when the first file needs it (`magick_init`),
/// never at start. A folder that does not load is said once in the log, and its error is given
/// again, without trying again, until the program starts anew.
pub(crate) fn load() -> Result<(), String> {
    static LOADED: OnceLock<Result<(), String>> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    if let Some(r) = LOADED.get() {
        return r.clone();
    }
    // Two thumbnails asking at once load it once.
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(r) = LOADED.get() {
        return r.clone();
    }
    let Some(dir) = folder() else { return Err(crate::decode::MAGICK_MISSING.into()) };
    let r = open(&dir);
    match &r {
        Ok(()) => log!("ImageMagick: loaded from {}", dir.display()),
        Err(e) => log!("ImageMagick: ERROR {e}"),
    }
    LOADED.get_or_init(|| r).clone()
}

/// Loads every library of ImageMagick in `dir` by its full path, the two main ones last, and
/// points ImageMagick at its coders and settings there. A library already loaded is the one
/// Windows gives to whoever asks for its name later: the delayed loading of the program's
/// imports and the coders' own imports find these, not a copy elsewhere.
fn open(dir: &Path) -> Result<(), String> {
    let mut libs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("CORE_RL_") && n.ends_with(".dll") && !MAIN.contains(&n)))
        .collect();
    libs.sort();
    for p in &libs {
        if let Err(e) = keep_loaded(p) {
            // A delegate library that does not load only matters to its coders: said, not fatal.
            log!("ImageMagick: {e}");
        }
    }
    for name in MAIN {
        keep_loaded(&dir.join(name))?;
    }
    coders_in(dir);
    Ok(())
}

/// `path` loaded for good, its own imports looked for beside it first
/// (`LOAD_WITH_ALTERED_SEARCH_PATH`), not beside the exe, where an older EyeCanSee updated by the
/// zip may have left its own.
fn keep_loaded(path: &Path) -> Result<(), String> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    // SAFETY: ImageMagick's libraries, checked by SHA-256 when downloaded (or given on purpose by
    // `EYECANSEE_MAGICK`); loading them runs only their start-up code. Never unloaded: the
    // program keeps calling into them.
    let lib = unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|e| format!("{}: {e}", path.display()))?;
    std::mem::forget(lib);
    Ok(())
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
