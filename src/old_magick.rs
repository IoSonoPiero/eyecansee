//! The ImageMagick of 0.78.0 left next to the exe of a zip copy (audit 6/12 C.8, #389). Up to
//! 0.78.0 the zip carried ImageMagick beside `eyecansee.exe`; from 0.79.0 it is an add-on
//! downloaded on request (`magick_win.rs`). The zip's update copies the new files over the old
//! ones and removes nothing, and it is the script of the copy being updated (0.78.0's) that
//! runs: a newer zip copy removes them when it starts. The same names the installer removes
//! (`[InstallDelete]` of `tools/eyecansee.iss`, a test keeps the two lists the same), and only
//! in a folder that is surely 0.78.0's.

use std::path::{Path, PathBuf};

/// What 0.78.0's zip put next to the exe: ImageMagick's libraries, coders and filters (in
/// `modules`), settings and the Microsoft runtime that came with them. `*` stands for any text, as
/// in the installer; `\` between folders, as the installer writes them. In `modules` only
/// ImageMagick's own files: the zip may have been unpacked into a folder shared with other
/// programs (audit 8/12 C8.1).
const LEFT: &[&str] = &[
    r"modules\coders\IM_MOD_RL_*.dll",
    r"modules\filters\FILTER_*.dll",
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

/// The folders of `LEFT`, inner ones first: each removed only when nothing is left in it, as the
/// installer's `dirifempty`.
const FOLDERS: &[&str] = &[r"modules\coders", r"modules\filters", "modules"];

/// `rel` (folders split by `\`) under `dir`, on any system.
fn under(dir: &Path, rel: &str) -> PathBuf {
    rel.split('\\').fold(dir.to_path_buf(), |p, part| p.join(part))
}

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

/// The files of 0.78.0's ImageMagick in `dir` (never a folder); none where `held_old` says no.
fn leftovers(dir: &Path) -> Vec<PathBuf> {
    if !held_old(dir) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for pattern in LEFT {
        let (folder, name) = pattern.rsplit_once('\\').unwrap_or(("", pattern));
        let Ok(entries) = std::fs::read_dir(under(dir, folder)) else { continue };
        found.extend(
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
                .filter(|e| e.file_name().to_str().is_some_and(|n| matches(name, n)))
                .map(|e| e.path()),
        );
    }
    found.sort();
    found.dedup();
    found
}

/// Removes 0.78.0's ImageMagick from `dir`; how many of its files and folders went. One that
/// cannot be removed (in use) is said in the log and stays until the next start. The folders of
/// `modules` go only if nothing else is in them.
fn remove_from(dir: &Path) -> usize {
    let found = leftovers(dir);
    if found.is_empty() {
        return 0;
    }
    let mut removed = 0;
    for path in found {
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => log!("old ImageMagick: {} not removed: {e}", path.display()),
        }
    }
    removed + FOLDERS.iter().filter(|f| std::fs::remove_dir(under(dir, f)).is_ok()).count()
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
        assert_eq!(removed, OLD.len() + FOLDERS.len(), "every file, then the three folders of modules, left empty");
    }

    /// Audit 8/12 C8.1: in `modules` only ImageMagick's coders and filters go, as the installer
    /// removes them (IN1); another program's files there stay, with the folders that hold them,
    /// and a folder goes only when nothing is left in it.
    #[test]
    fn c8_1_other_files_in_modules_stay() {
        let dir = scratch("shared");
        let others = ["modules/altro.txt", "modules/coders/altro.dll"];
        put(&dir, KEPT);
        put(&dir, OLD);
        put(&dir, &others);
        remove_from(&dir);
        let left = files(&dir);
        let filters = dir.join("modules").join("filters").exists();
        let _ = std::fs::remove_dir_all(&dir);
        let mut expected: Vec<&str> = KEPT.iter().chain(others.iter()).copied().collect();
        expected.sort_unstable();
        assert_eq!(left, expected);
        assert!(!filters, "modules/filters, left empty, goes");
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

    /// The names are those the installer removes from its folder (`[InstallDelete]`: in
    /// `modules` its coders and filters, then the folders if empty, IN1; audit 8/12 C8.1) and,
    /// by the first name of each, those it counts as 0.78.0's when it decides whose the folder is
    /// (`MagickNames`).
    #[test]
    fn c8_the_same_names_as_the_installer() {
        let iss = include_str!("../tools/eyecansee.iss");
        let section = iss.split("[InstallDelete]").nth(1).unwrap().split("\n[").next().unwrap();
        let removed_by = |kind: &str| -> Vec<&str> {
            let mut names: Vec<&str> = section
                .lines()
                .filter(|l| l.starts_with(&format!("Type: {kind};")))
                .map(|l| l.split("Name: \"{app}\\").nth(1).and_then(|n| n.split('"').next()).unwrap_or(l))
                .collect();
            names.sort_unstable();
            names
        };
        let mut here = LEFT.to_vec();
        here.sort_unstable();
        assert_eq!(removed_by("files"), here);
        let mut folders = FOLDERS.to_vec();
        folders.sort_unstable();
        assert_eq!(removed_by("dirifempty"), folders);
        let counted = iss.split("MagickNames = '").nth(1).expect("MagickNames").split('\'').next().unwrap();
        let mut counted: Vec<&str> = counted.split('|').collect();
        counted.sort_unstable();
        let mut first: Vec<&str> = LEFT.iter().map(|p| p.split('\\').next().unwrap()).collect();
        first.sort_unstable();
        first.dedup();
        assert_eq!(counted, first);
    }
}
