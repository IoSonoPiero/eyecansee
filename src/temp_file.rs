//! New files in the system's temporary folder that only the user can read (#176), and the ones a
//! copy of the app closed by force left there, removed at the next start. Without the interface.

use std::path::{Path, PathBuf};

/// A new file in the temporary folder, `{prefix}{process}-{random}.{ext}`: only the user can read
/// it, its name nobody can work out beforehand, never written through a link or over a file
/// already there (`create_new`).
pub(crate) fn create(prefix: &str, ext: &str) -> std::io::Result<(PathBuf, std::fs::File)> {
    unnamed(prefix, ext, new_private)
}

/// The end of the name of a folder of `create_folder`.
const FOLDER: &str = "parts";

/// As `create`, a new folder that only the user can open: whoever asks for it removes it with what is in it.
pub(crate) fn create_folder(prefix: &str) -> std::io::Result<PathBuf> {
    let new = |path: &Path| {
        #[allow(unused_mut, reason = "on Windows the temporary folder is the user's own")]
        let mut dir = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
        dir.create(path)
    };
    unnamed(prefix, FOLDER, new).map(|(path, ())| path)
}

/// What `new` makes in the temporary folder, under a name as `create` says.
fn unnamed<T>(prefix: &str, ext: &str, new: impl Fn(&Path) -> std::io::Result<T>) -> std::io::Result<(PathBuf, T)> {
    use std::hash::{BuildHasher, Hasher};
    for _ in 0..8 {
        // Keys seeded from the system's random source, new for each `RandomState`.
        let n = std::hash::RandomState::new().build_hasher().finish();
        let path = std::env::temp_dir().join(format!("{prefix}{}-{n:016x}.{ext}", std::process::id()));
        match new(&path) {
            Ok(made) => return Ok((path, made)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no new name for the temporary copy"))
}

/// A new file only the user can read; an error when the name is taken, even by a link.
pub(crate) fn new_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)
}

/// Whether `name`, in the temporary folder, is one of the app's temporary files: the copies of
/// videos (`video_read`), of CAD models (`occt`) and of PDFs (`pdf`), FFmpeg's files (`ffmpeg_files::temp`, also
/// for a turned video), the clip of the card's probe (`ffmpeg::try_card`) and the sheets of a print
/// on Linux (`print::linux`). The test copy has its own names.
fn old(name: &str) -> bool {
    let ffmpeg = ["in", "out", "turn", "card"].iter().any(|what| name.starts_with(&format!("{}-{what}-", crate::test_copy::NAME)));
    ffmpeg || (name.starts_with(&crate::video_read::temp_prefix()) && name.ends_with(".tmp")) || name.starts_with(&crate::occt::temp_prefix()) || pdf_copy(name) || print_sheets(name)
}

/// The sheets of a print on Linux, a PDF (`print::linux`, audit 15/12, S.1): with `.pdf` at the end,
/// not the folders of the tests, such as `eyecansee-print-pdf-<process>`.
fn print_sheets(name: &str) -> bool {
    #[cfg(all(feature = "print", target_os = "linux"))]
    return name.starts_with(&crate::print::temp_prefix()) && name.ends_with(".pdf");
    #[cfg(not(all(feature = "print", target_os = "linux")))]
    {
        let _ = name;
        false
    }
}

/// A copy of a PDF for its engine (`pdf::OnDisk`, #396).
fn pdf_copy(name: &str) -> bool {
    #[cfg(feature = "pdf")]
    return name.starts_with(&crate::pdf::temp_prefix());
    #[cfg(not(feature = "pdf"))]
    {
        let _ = name;
        false
    }
}

/// At start (after `single::start`, so no other copy of the app is using them): the copies a
/// copy of the app closed by force or crashed left in the temporary folder. And what a stopped
/// download of a component left (`component::remove_parts`), and the lock files of the saves
/// (`save_lock::tidy`), and what an encryption or a decryption cut short left (`crypt::tidy`, on a
/// thread of its own: it can be on a share that does not answer). Not with `EYECANSEE_MULTI`: another
/// instance may be using them.
pub(crate) fn remove_old_copies() {
    if !crate::single::multi() {
        if let Some(line) = remove_old_in(&std::env::temp_dir()) {
            log!("{line}");
        }
        crate::open_copy::tidy();
        crate::transfer::remove_left(false);
        crate::component::remove_parts();
        crate::save_lock::tidy();
        crate::crypt::tidy();
    }
}

fn remove_old_in(dir: &Path) -> Option<String> {
    remove_in(dir, "old temporary copies", old)
}

/// The files of `dir` whose name is `ours`, removed; and the line for the log, of `what`: how many
/// went, how many did not and why, each reason with the names. `None` when there were none.
pub(crate) fn remove_in(dir: &Path, what: &str, ours: impl Fn(&str) -> bool) -> Option<String> {
    let (mut gone, mut left) = (0, std::collections::BTreeMap::<String, Vec<String>>::new());
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !ours(&name) {
            continue;
        }
        // Of folders only those of `create_folder`; what a link in them leads to stays.
        let folder = name.starts_with(&crate::occt::temp_prefix()) && name.ends_with(&format!(".{FOLDER}"));
        match if folder { std::fs::remove_dir_all(entry.path()) } else { std::fs::remove_file(entry.path()) } {
            Ok(()) => gone += 1,
            Err(e) => left.entry(e.to_string()).or_default().push(name),
        }
    }
    let kept: usize = left.values().map(Vec::len).sum();
    let why: String = left.iter().map(|(e, names)| format!("; {e}: {}", names.join(", "))).collect();
    (gone + kept > 0).then(|| format!("{what}: {gone} removed, {kept} not removed{why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file made for the copy is never one already there: a link under its name is refused,
    /// and the file it points to stays as it was.
    #[test]
    #[cfg(unix)]
    fn new_private_refuses_a_link() {
        let dir = std::env::temp_dir().join(format!("eyecansee-occt-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ours"), b"ours").unwrap();
        std::os::unix::fs::symlink(dir.join("ours"), dir.join("copy.step")).unwrap();
        std::os::unix::fs::symlink(dir.join("nowhere"), dir.join("dangling.step")).unwrap();
        let link = new_private(&dir.join("copy.step")).map(|_| ()).map_err(|e| e.kind());
        let dangling = new_private(&dir.join("dangling.step")).map(|_| ()).map_err(|e| e.kind());
        let (ours, nowhere) = (std::fs::read(dir.join("ours")).unwrap(), dir.join("nowhere").exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(link, Err(std::io::ErrorKind::AlreadyExists));
        assert_eq!(dangling, Err(std::io::ErrorKind::AlreadyExists));
        assert_eq!(ours, b"ours");
        assert!(!nowhere);
    }

    /// The copies left by an earlier run go at start, and nothing else in the folder.
    #[test]
    fn old_copies_removed() {
        let dir = std::env::temp_dir().join(format!("eyecansee-temp-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = [dir.join(format!("{}123-00ff.step", crate::occt::temp_prefix())), dir.join(format!("{}123-4.tmp", crate::video_read::temp_prefix()))];
        let others = [dir.join(format!("{}1-0.mp4", crate::video_read::temp_prefix())), dir.join("model.step"), dir.join("cad-1.step"), dir.join("video-1-0.tmp")];
        for f in others.iter().chain(&old) {
            std::fs::write(f, b"x").unwrap();
        }
        remove_old_in(&dir);
        let (gone, kept) = (old.iter().all(|f| !f.exists()), others.iter().all(|f| f.exists()));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(gone && kept);
    }

    /// STEPPEZZI: the folder of an assembly and its parts left by a run closed by force goes at start, with
    /// what is in it; not what a link in it leads to, nor a folder with another name.
    #[test]
    fn old_folders_of_parts_removed() {
        let dir = crate::test_folders::Scratch::new("eyecansee-temp-parts");
        let folder = |name: &str| {
            std::fs::create_dir(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("made-up.step"), b"x").unwrap();
            dir.join(name)
        };
        let old = folder(&format!("{}123-00ff.{FOLDER}", crate::occt::temp_prefix()));
        let others = [folder("made-up.parts"), folder("mine")];
        #[cfg(unix)]
        std::os::unix::fs::symlink(&others[1], old.join("link")).unwrap();
        assert_eq!(remove_old_in(&dir).as_deref(), Some("old temporary copies: 1 removed, 0 not removed"));
        assert!(!old.exists() && others.iter().all(|f| f.join("made-up.step").exists()));
    }

    /// The log says how many went and how many did not, with why: a folder with the name of a copy
    /// (left by a test) was said removed and stayed (Windows 11, 14/12). Nothing to remove, no line.
    #[test]
    fn the_log_tells_what_stayed() {
        let dir = std::env::temp_dir().join(format!("eyecansee-temp-said-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.step"), b"x").unwrap();
        let nothing = remove_old_in(&dir);
        let name = |n: u8| format!("{}123-{n}.step", crate::occt::temp_prefix());
        for n in [1, 2] {
            std::fs::write(dir.join(name(n)), b"x").unwrap();
        }
        let went = remove_old_in(&dir);
        std::fs::write(dir.join(name(1)), b"x").unwrap();
        // A folder is not removed as a file, on any system.
        std::fs::create_dir(dir.join(name(3))).unwrap();
        let why = std::fs::remove_file(dir.join(name(3))).unwrap_err();
        let some = remove_old_in(&dir);
        let stayed = dir.join(name(3)).exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(nothing, None);
        assert_eq!(went.as_deref(), Some("old temporary copies: 2 removed, 0 not removed"));
        assert_eq!(some, Some(format!("old temporary copies: 1 removed, 1 not removed; {why}: {}", name(3))));
        assert!(stayed);
    }

    /// A copy of a PDF for its engine left by a run closed by force goes at start too (#396).
    #[cfg(feature = "pdf")]
    #[test]
    fn old_pdf_copies_removed() {
        assert!(old(&format!("{}123-00ff.pdf", crate::pdf::temp_prefix())));
        assert!(!old("pdf-123-00ff.pdf") && !old("contract.pdf"));
    }

    /// The sheets of a print on Linux left by a run closed by force go at start too (audit 15/12,
    /// S.1); a folder of the tests with the same start does not.
    #[cfg(all(feature = "print", target_os = "linux"))]
    #[test]
    fn old_print_sheets_removed() {
        let prefix = crate::print::temp_prefix();
        assert!(old(&format!("{prefix}123-00ff.pdf")));
        assert!(!old(&format!("{prefix}pdf-123")) && !old("print-123-00ff.pdf") && !old("contract.pdf"));
    }

    /// #190 (audit 4.15 b): FFmpeg's temporary files (the copy of an original, a new file, a
    /// turned video, the clip of the card's probe) left by a run closed by force were never
    /// removed. They go at start too, and nothing else.
    #[test]
    fn ffmpeg_files_removed_at_start() {
        let dir = std::env::temp_dir().join(format!("eyecansee-temp-ffmpeg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = crate::test_copy::NAME;
        let old = ["in-12-ab.mp4", "out-12-ab.mkv", "turn-in-12-ab.mov", "turn-out-12-ab.mov", "card-12-h264_qsv.mkv"].map(|n| dir.join(format!("{name}-{n}")));
        let others = [dir.join(format!("{name}-inside.mp4")), dir.join("in-12-ab.mp4"), dir.join("clip-out-1.mkv")];
        for f in others.iter().chain(&old) {
            std::fs::write(f, b"x").unwrap();
        }
        remove_old_in(&dir);
        let left: Vec<_> = old.iter().filter(|f| f.exists()).map(|f| f.file_name().unwrap().to_owned()).collect();
        let kept = others.iter().all(|f| f.exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(left.is_empty(), "left at start: {left:?}");
        assert!(kept);
    }
}
