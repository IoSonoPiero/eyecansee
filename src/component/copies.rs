//! Windows: the components are shared by the copies of EyeCanSee of a user, the installer's, the zip and
//! Scoop's, and the uninstaller of the first deleted them to the others too (COMDIS). Each copy without an
//! uninstaller of ours leaves a mark among them, with the path of its exe; `tools/eyecansee.iss` reads the
//! marks, and while one of those copies may still be there it sets the components aside, as the uninstaller
//! of an older version deletes their folder whole, and puts them back at its end (`SetComponentsAside`).
//! Cut short in between, they come back here, at the next start.

use std::path::Path;

/// How the marks begin, the same as in `tools/eyecansee.iss`.
const MARK: &str = ".copy-";

/// What the uninstaller adds to the name of the components' folder set aside, the same as there.
const ASIDE: &str = "-kept";

/// At start, and once a component is installed: this copy's mark, when no uninstaller of ours goes with it
/// and there are components.
pub(crate) fn mark() {
    if let (Some(me), Some(dir)) = (crate::desktop_icon::me(), super::dir())
        && me.copy == crate::desktop_icon::Copy::Zip
        && dir.is_dir()
        && let Err(e) = mark_in(&dir, &me.exe)
    {
        log!("component: no mark of this copy for the uninstaller: {e}");
    }
}

/// The mark of the copy `exe` in `dir`: its path after the three bytes that say UTF-8 to Inno Setup. One that
/// is not text gives an empty mark, which the uninstaller takes for a copy that may be there.
fn mark_in(dir: &Path, exe: &Path) -> std::io::Result<()> {
    let digest = ring::digest::digest(&ring::digest::SHA256, exe.as_os_str().as_encoded_bytes());
    let name: String = digest.as_ref()[..8].iter().map(|b| format!("{b:02x}")).collect();
    let (mark, said) = (dir.join(format!("{MARK}{name}")), exe.to_str().map(|exe| format!("\u{feff}{exe}")).unwrap_or_default());
    if std::fs::read(&mark).is_ok_and(|now| now == said.as_bytes()) { Ok(()) } else { std::fs::write(&mark, said) }
}

/// What an uninstaller cut short left aside, back among the components in `dir`; of those downloaded again
/// meanwhile, the new ones stay.
pub(super) fn bring_back(dir: &Path) {
    let Some((above, own)) = dir.parent().zip(dir.file_name()) else { return };
    let aside = format!("{}{ASIDE}", own.to_string_lossy());
    for kept in std::fs::read_dir(above).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&aside)).map(|e| e.path()) {
        let _ = std::fs::create_dir(dir);
        for entry in std::fs::read_dir(&kept).into_iter().flatten().flatten() {
            let to = dir.join(entry.file_name());
            if to.symlink_metadata().is_err() {
                let r = std::fs::rename(entry.path(), &to);
                log!("component: {to:?}, set aside by an uninstaller, back: {r:?}");
            }
        }
        // Only if each name of what is left is there again: one that could not come back is tried at the next start.
        let all = std::fs::read_dir(&kept).is_ok_and(|mut left| left.all(|e| e.is_ok_and(|e| dir.join(e.file_name()).symlink_metadata().is_ok())));
        if all {
            let _ = std::fs::remove_dir_all(&kept);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-copies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    /// One mark for each copy, however often it starts, with the path of its exe as Inno Setup reads it: in
    /// UTF-8, said so by its first bytes. A new version of a component leaves the marks.
    #[test]
    fn each_copy_has_its_mark() {
        let dir = folder("mark");
        let components = dir.join("components");
        std::fs::create_dir(&components).unwrap();
        // Made-up places.
        let (one, two) = (Path::new(r"D:\Made up è\eyecansee.exe"), Path::new(r"C:\made-up\eyecansee.exe"));
        for exe in [one, one, two] {
            mark_in(&components, exe).unwrap();
        }
        super::super::remove_old(&components, &super::super::VIDEO.unwrap());
        let marks = names(&components);
        let said: std::collections::BTreeSet<String> = marks.iter().map(|m| std::fs::read_to_string(components.join(m)).unwrap()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(marks.len() == 2 && marks.iter().all(|m| m.starts_with(MARK)), "{marks:?}");
        assert_eq!(said, [one, two].map(|exe| format!("\u{feff}{}", exe.display())).into());
    }

    /// The components set aside by an uninstaller that did not end come back, also where a copy has
    /// downloaded some again meanwhile; what is there stays as it is. Nothing else is touched.
    #[test]
    fn set_aside_by_an_uninstaller_cut_short_they_come_back() {
        for again in [false, true] {
            let dir = folder(if again { "aside-again" } else { "aside" });
            let (components, aside) = (dir.join("components"), dir.join(format!("components{ASIDE}")));
            for (folder, file) in [(&aside, "made-up-1/a"), (&aside, "made-up-2/b"), (&dir, "components-store/c")] {
                std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
                std::fs::write(folder.join(file), "made up, of before").unwrap();
            }
            if again {
                std::fs::create_dir_all(components.join("made-up-1")).unwrap();
                std::fs::write(components.join("made-up-1/a"), "made up, downloaded again").unwrap();
            }
            bring_back(&components);
            let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
            let (now, files) = (names(&dir), ["components/made-up-1/a", "components/made-up-2/b", "components-store/c"].map(read));
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(now, ["components", "components-store"], "again {again}");
            assert_eq!(files, [if again { "made up, downloaded again" } else { "made up, of before" }, "made up, of before", "made up, of before"], "again {again}");
        }
    }
}
