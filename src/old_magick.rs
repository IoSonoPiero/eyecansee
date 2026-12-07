//! The ImageMagick of 0.78.0 left next to the exe of a zip copy (audit 6/12 C.8, #389). Up to
//! 0.78.0 the zip carried ImageMagick beside `eyecansee.exe`; from 0.79.0 it is an add-on
//! downloaded on request (`magick_win.rs`). The zip's update copies the new files over the old
//! ones and removes nothing, and it is the script of the copy being updated (0.78.0's) that
//! runs: a newer zip copy removes them when it starts. The same names the installer removes
//! (`[InstallDelete]` of `tools/eyecansee.iss`, a test keeps the two lists the same), and only
//! in a folder that is surely 0.78.0's.

use std::path::{Path, PathBuf};

/// What 0.78.0's zip put next to the exe: ImageMagick's libraries, coders (`modules`), settings
/// and the Microsoft runtime that came with them. `*` stands for any text, as in the installer.
const LEFT: &[&str] = &[
    "modules",
    "CORE_RL_*.dll",
    "mfc140u.dll",
    "msvcp140*.dll",
    "vcomp140.dll",
    "vcruntime140*.dll",
    "sRGB.icc",
    "colors.xml",
    "configure.xml",
    "delegates.xml",
    "english.xml",
    "locale.xml",
    "log.xml",
    "mime.xml",
    "policy.xml",
    "thresholds.xml",
    "type-ghostscript.xml",
    "type.xml",
];

/// Whether `name` is one of `pattern`, with at most one `*`; letters in either case, as Windows
/// names them.
fn matches(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_ascii_lowercase(), name.to_ascii_lowercase());
    match pattern.split_once('*') {
        Some((start, end)) => name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end),
        None => pattern == name,
    }
}

/// Whether `dir` is the folder of a copy that held 0.78.0: its exe, ImageMagick's main library
/// and its coders beside it. Never a folder with `magick.exe`: an ImageMagick installed there by
/// itself (0.78.0's zip had no `magick.exe`).
fn held_old(dir: &Path) -> bool {
    dir.join("eyecansee.exe").is_file() && dir.join("CORE_RL_MagickCore_.dll").is_file() && dir.join("modules").is_dir() && !dir.join("magick.exe").exists()
}

/// The files and folders of 0.78.0's ImageMagick in `dir`; none where `held_old` says no.
fn leftovers(dir: &Path) -> Vec<PathBuf> {
    if !held_old(dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| LEFT.iter().any(|p| matches(p, n))))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// Removes 0.78.0's ImageMagick from `dir`; how many of its files and folders went. One that
/// cannot be removed (in use) is said in the log and stays until the next start.
fn remove_from(dir: &Path) -> usize {
    let mut removed = 0;
    for path in leftovers(dir) {
        let r = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        match r {
            Ok(()) => removed += 1,
            Err(e) => log!("old ImageMagick: {} not removed: {e}", path.display()),
        }
    }
    removed
}

/// At start, in the zip copy on Windows: 0.78.0's ImageMagick removed from beside the exe, on a
/// thread of its own. Nothing of it is loaded: the add-on is loaded by full path from its own
/// folder (`magick_win::keep_loaded`).
pub(crate) fn at_start() {
    let Some(me) = crate::desktop_icon::me() else { return };
    if me.copy != crate::desktop_icon::Copy::Zip {
        return;
    }
    let Some(dir) = me.exe.parent().map(Path::to_path_buf) else { return };
    std::thread::spawn(move || {
        let removed = remove_from(&dir);
        if removed > 0 {
            log!("old ImageMagick: {removed} files and folders of 0.78.0 removed from {}", dir.display());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test, made empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-old-magick-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes `files` (with their folders) under `dir`.
    fn put(dir: &Path, files: &[&str]) {
        for f in files {
            let path = dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
    }

    /// Every file under `dir`, by its path from there, `/` between the folders.
    fn files(dir: &Path) -> Vec<String> {
        let mut all = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else {
                    all.push(e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        all.sort();
        all
    }

    /// What a zip copy updated from 0.78.0 has beside the exe, among the files of the user.
    const OLD: &[&str] = &[
        "CORE_RL_MagickCore_.dll",
        "CORE_RL_MagickWand_.dll",
        "CORE_RL_zlib_.dll",
        "modules/coders/IM_MOD_RL_xcf_.dll",
        "modules/filters/FILTER_analyze_.dll",
        "vcruntime140.dll",
        "VCRUNTIME140_1.dll",
        "msvcp140.dll",
        "msvcp140_atomic_wait.dll",
        "vcomp140.dll",
        "mfc140u.dll",
        "sRGB.icc",
        "policy.xml",
        "colors.xml",
        "type-ghostscript.xml",
    ];
    const KEPT: &[&str] = &["LICENSE.txt", "THIRD-PARTY-LICENSES.txt", "eyecansee.exe", "my-notes.xml", "photo.jpg"];

    /// Audit 6/12 C.8: in a zip copy updated from 0.78.0 the old ImageMagick goes, the exe, the
    /// licences and the user's own files stay.
    #[test]
    fn c8_old_imagemagick_removed_from_a_zip_copy() {
        let dir = scratch("updated");
        put(&dir, KEPT);
        put(&dir, OLD);
        let removed = remove_from(&dir);
        let left = files(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, KEPT, "removed {removed}");
        assert_eq!(removed, OLD.len() - 1, "the two files of modules go with their folder");
    }

    /// Nothing is touched in a folder that is not surely 0.78.0's: without ImageMagick's main
    /// library (another program's runtime and `modules`), without the exe, or with `magick.exe`.
    #[test]
    fn c8_other_folders_untouched() {
        let others: [(&str, &[&str]); 3] = [
            ("no-core", &["eyecansee.exe", "vcruntime140.dll", "modules/coders/x.dll", "policy.xml"]),
            ("no-exe", &["CORE_RL_MagickCore_.dll", "modules/coders/x.dll", "policy.xml"]),
            ("magick", &["eyecansee.exe", "magick.exe", "CORE_RL_MagickCore_.dll", "modules/coders/x.dll", "policy.xml"]),
        ];
        for (name, put_there) in others {
            let dir = scratch(name);
            put(&dir, put_there);
            let removed = remove_from(&dir);
            let left = files(&dir);
            let _ = std::fs::remove_dir_all(&dir);
            let mut all: Vec<String> = put_there.iter().map(|s| s.to_string()).collect();
            all.sort();
            assert_eq!((removed, left), (0, all), "{name}");
        }
    }

    /// The names are those the installer removes from its folder (`[InstallDelete]`, where
    /// `modules` goes by its coders and filters, IN1) and those it counts as 0.78.0's when it
    /// decides whose the folder is (`MagickNames`).
    #[test]
    fn c8_the_same_names_as_the_installer() {
        let iss = include_str!("../tools/eyecansee.iss");
        let section = iss.split("[InstallDelete]").nth(1).unwrap().split("\n[").next().unwrap();
        let mut installer: Vec<&str> = section
            .lines()
            .filter(|l| l.starts_with("Type:"))
            .map(|l| l.split("Name: \"{app}\\").nth(1).and_then(|n| n.split('"').next()).unwrap_or(l))
            .map(|n| if n.starts_with(r"modules\") { "modules" } else { n })
            .collect();
        installer.sort_unstable();
        installer.dedup();
        let counted = iss.split("MagickNames = '").nth(1).expect("MagickNames").split('\'').next().unwrap();
        let mut counted: Vec<&str> = counted.split('|').collect();
        counted.sort_unstable();
        let mut here = LEFT.to_vec();
        here.sort_unstable();
        assert_eq!(installer, here);
        assert_eq!(counted, here);
    }
}
