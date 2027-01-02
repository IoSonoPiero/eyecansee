//! STEP, IGES and BREP models through the CAD engine: Open CASCADE Technology with our small
//! program (`tools/occt/`), downloaded when needed (`component::OCCT`) and started for each file
//! (`occt_engine`, #175). The engine reads paths: a local file is given as it is, one from a phone
//! or a server goes to a temporary copy, an assembly with its parts. Its surfaces come back as
//! triangles with their colours and become a `model::Mesh` for the 3D viewer.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use crate::model::{Builder, Mesh, Sibling};
use crate::occt_engine::{Raw, Use, no_copy};

// The parts of a STEP assembly that are in other files (STEPAVV): in `occt/parts.rs`.
pub(crate) mod parts;

pub(crate) const OCCT: &[&str] = &["step", "stp", "iges", "igs", "brep", "brp"];

/// A STEP, IGES or BREP file, when the engine is there or can be downloaded: without it the
/// viewer offers the download (`cad_engine`).
pub fn is_occt(name: &str) -> bool {
    occt_name(name) && (crate::component::OCCT.is_some() || available())
}

#[cfg(test)]
thread_local! {
    /// Calls of `needs_engine` on this thread (audit 6/12 P.1: the menu bar asked it of every file
    /// of the folder at every frame).
    pub static NEEDS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A STEP, IGES or BREP file that needs the engine, still to be downloaded.
pub fn needs_engine(name: &str) -> bool {
    #[cfg(test)]
    NEEDS_ASKED.with(|n| n.set(n.get() + 1));
    occt_name(name) && crate::component::OCCT.is_some() && !available()
}

pub(crate) fn occt_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| OCCT.contains(&e.to_lowercase().as_str()))
}

/// Where the engine is: `EYECANSEE_OCCT` (to try a build), otherwise the program in the
/// component's folder.
fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("EYECANSEE_OCCT") {
        return Some(PathBuf::from(p));
    }
    let c = crate::component::OCCT.filter(|_| !broken())?;
    crate::component::path(&c).filter(|p| p.is_file()).map(crate::win_root::for_a_child)
}

/// The engine downloaded did not start (`read`): missing until it is downloaded again.
fn broken() -> bool {
    std::env::var_os("EYECANSEE_OCCT").is_none() && crate::component::OCCT.is_some_and(|c| crate::component::broken(c.kind))
}

/// The error without the engine: the grid shows the model's sign waiting for the download.
pub const MISSING: &str = "the CAD engine is missing";

/// The engine is there (downloaded, or given by `EYECANSEE_OCCT`): looked for on disk only for
/// STEP, IGES and BREP files; once found, remembered; missing, looked for again only after a
/// download (`component::Presence`).
pub fn available() -> bool {
    static THERE: crate::component::Presence = crate::component::Presence::new();
    !broken() && THERE.get(|| program().is_some())
}

/// A temporary copy of the file, or the folder of one with its parts (`parts::gather`), deleted when dropped.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0).or_else(|_| std::fs::remove_dir_all(&self.0));
    }
}

/// The start of the copies' names, by which those left by a copy of the app closed by force are
/// found again (`temp_file::remove_old_copies`); the test copy has its own.
pub(crate) fn temp_prefix() -> String {
    format!("{}-cad-", crate::test_copy::NAME)
}

/// The copy for a model from a phone or a server, in the temporary folder: a new file that only
/// the user can read, under a name nobody can work out beforehand, never written through a link
/// or over a file already there (`create_new`).
fn temp_copy(bytes: &[u8], ext: &str) -> Result<Temp, String> {
    let (path, mut f) = crate::temp_file::create(&temp_prefix(), ext).map_err(|e| no_copy(&e))?;
    let temp = Temp(path);
    std::io::Write::write_all(&mut f, bytes).map_err(|e| no_copy(&e))?;
    Ok(temp)
}

thread_local! {
    /// The model's own file on this computer, while it is read (`from_file`).
    static FILE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// What the model is read for, while it is read (`from_file_as`).
    static USE: std::cell::Cell<Use> = const { std::cell::Cell::new(Use::Viewer) };
}

/// The file at `path` on this computer, for `from_file`: not through gvfs, slow and fragile
/// with a phone (FATTI), nor one that is not a file (`Store::local_to_read`), where the engine
/// keeps reading a copy.
pub(crate) fn local(op: &crate::source::Store, path: &str) -> Option<PathBuf> {
    op.local_to_read(path).filter(|_| !op.gvfs(path))
}

/// `f` reads one file, whose path on this computer is `file` (`local`): if it is a
/// model for the engine, the engine gets that path, with no copy. Without it (a phone, a server)
/// the engine gets a copy.
pub(crate) fn from_file<T>(file: Option<PathBuf>, f: impl FnOnce() -> T) -> T {
    from_file_as(file, Use::Viewer, f)
}

/// `from_file` for a thumbnail or the conversion of a folder (`use_`): their time and their lane.
pub(crate) fn from_file_as<T>(file: Option<PathBuf>, use_: Use, f: impl FnOnce() -> T) -> T {
    /// Puts back what was there, also when `f` panics: the thread may read a remote file next.
    struct Back(Option<PathBuf>, Use);
    impl Drop for Back {
        fn drop(&mut self) {
            FILE.set(self.0.take());
            USE.set(self.1);
        }
    }
    let _back = Back(FILE.replace(file), USE.replace(use_));
    f()
}

/// A text BREP with a number of more than 40 digits: an edge running to infinity (OCCT's test
/// `infinite_line.brep`, ±2·10^103), which Open CASCADE's reader never finishes reading.
// ponytail: a look at the text, not at the geometry; the engine has no way to give up
fn endless(bytes: &[u8]) -> bool {
    let text = bytes.trim_ascii_start().starts_with(b"CASCADE Topology");
    text && bytes.split(|c| !c.is_ascii_digit()).any(|digits| digits.len() > 40)
}

/// The file the engine reads: the local file as it is, when it is the one read (a drawing's
/// picture is read in the same `from_file` as the drawing); a copy for the others, kept with it. The copy
/// of a STEP assembly is in a folder with its parts, read by `beside` (`parts::gather`).
fn engine_file(bytes: &[u8], name: &str, beside: Option<Sibling>) -> Result<(PathBuf, Option<Temp>), String> {
    let local = FILE.with_borrow(Clone::clone).filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() == bytes.len() as u64));
    if let Some(file) = local {
        return Ok((file, None));
    }
    match beside.map(|sibling| (parts::outside(bytes), sibling)) {
        Some((parts, sibling)) if !parts.is_empty() => parts::gather(bytes, name, parts, sibling).map(|(file, folder)| (file, Some(folder))),
        _ => {
            let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
            temp_copy(bytes, &ext).map(|copy| (copy.0.clone(), Some(copy)))
        }
    }
}

/// The model `bytes` of the file `name`; `sibling` reads the parts of an assembly from a phone or a server.
pub fn read(bytes: &[u8], name: &str, sibling: Sibling) -> Result<Mesh, String> {
    let use_ = USE.get();
    read_with(program(), use_, use_.wait(), bytes, name, sibling).map_err(|e| match crate::component::OCCT {
        _ if e != crate::occt_engine::NOT_STARTED => e,
        // Downloaded, and it does not run here: offered again, as if missing (MOTPARTE).
        Some(c) if std::env::var_os("EYECANSEE_OCCT").is_none() => {
            crate::component::broke(c.kind);
            MISSING.to_string()
        }
        _ => crate::occt_engine::not_working("not one to download again"),
    })
}

/// The kind of model the engine is told: 0 STEP, 1 IGES, 2 BREP.
pub(crate) fn kind_of(bytes: &[u8], name: &str) -> u8 {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    // A STEP file says so in its first line, whatever its name (one named .iges was seen).
    match ext.as_str() {
        _ if bytes.trim_ascii_start().starts_with(b"ISO-10303-21") => 0,
        "step" | "stp" => 0,
        "iges" | "igs" => 1,
        _ => 2,
    }
}

/// `read` with the engine `program`, for `use_`, within `wait`.
fn read_with(program: Option<PathBuf>, use_: Use, wait: Duration, bytes: &[u8], name: &str, sibling: Sibling) -> Result<Mesh, String> {
    let kind = kind_of(bytes, name);
    if kind == 2 && endless(bytes) {
        log!("occt engine: not asked, the BREP has geometry running to infinity: {name}");
        return Err(crate::occt_engine::endless());
    }
    let program = program.ok_or(MISSING)?;
    let slow = (use_ == Use::Thumbnail).then(|| slow_key(bytes));
    if slow.is_some_and(|key| too_slow().contains(&key)) {
        log!("occt engine: not asked, no thumbnail in time before: {name}");
        return Err(crate::occt_engine::timeout(wait));
    }
    // ponytail: a thumbnail of one from a phone or a server is made without its parts
    let beside = (kind == 0 && use_ != Use::Thumbnail).then_some(sibling);
    let (path, copy) = engine_file(bytes, name, beside)?;
    let read = crate::occt_engine::read(&program, &path, kind, use_, wait);
    if let Some(key) = slow.filter(|_| read.as_ref().is_err_and(|e| *e == crate::occt_engine::timeout(wait))) {
        too_slow().insert(key);
    }
    let mut mesh = mesh(read?)?;
    // The thumbnails say nothing; a copy alone is of a model that names no parts (`engine_file`).
    let alone = copy.as_ref().is_some_and(|copy| copy.0 == path);
    if kind == 0 && use_ != Use::Thumbnail && !alone && parts::missing(bytes, &path) {
        mesh.warnings.push(parts::MISSING);
    }
    Ok(mesh)
}

/// The models whose thumbnail took longer than its time, until EyeCanSee closes: every visit of
/// their folder started the engine again for each of them, for all of that time. The viewer, which
/// waits longer, still reads them.
fn too_slow() -> std::sync::MutexGuard<'static, HashSet<(usize, u64)>> {
    static MODELS: LazyLock<Mutex<HashSet<(usize, u64)>>> = LazyLock::new(Mutex::default);
    MODELS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a model is known by in `too_slow`: its bytes, so that one changed is tried again, wherever
/// it is.
fn slow_key(bytes: &[u8]) -> (usize, u64) {
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hasher::write(&mut hash, bytes);
    (bytes.len(), std::hash::Hasher::finish(&hash))
}

fn mesh(raw: Raw) -> Result<Mesh, String> {
    let mut b = Builder::default();
    let colors = raw.colors;
    let color = |i: usize| colors.as_ref().and_then(|c| c.get(i).copied());
    b.add(raw.pos, raw.tris, color)?;
    // CAD programs keep Z up.
    b.finish(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn names() {
        let huge = format!("\nCASCADE Topology V1\n1 0 -{}.0 {}.0\n", "2".repeat(104), "2".repeat(104));
        assert!(endless(huge.as_bytes()) && !endless(b"\nCASCADE Topology V1\n1 0 -1000.0 1000.0\n"));
        assert!(occt_name("a.STEP") && occt_name("b.stp") && occt_name("c.igs") && occt_name("d.brep") && !occt_name("e.stl"));
    }

    /// MOTPARTE (D533): an engine that was downloaded and does not start, damaged or not one that runs here, counts as
    /// missing: its models offer the download again, and it is not taken as already there.
    #[test]
    fn an_engine_that_does_not_start_is_offered_again() {
        use crate::audit_family_1::{own_folder_phases, phase};
        if own_folder_phases("occt::tests::an_engine_that_does_not_start_is_offered_again", &[], &["refused", "silent"]) {
            return;
        }
        let Some(c) = crate::component::OCCT else { return };
        crate::component::pretend_installed(&c);
        if phase() == "silent" {
            // Ends without a word of the engine's, as one that lacks a library of the system.
            #[cfg(unix)]
            {
                let program = crate::component::path(&c).unwrap();
                std::fs::write(&program, "#!/bin/sh\nexit 127\n").unwrap();
                std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            }
        }
        assert!(available() && !needs_engine("made-up.step"));
        let read = read(b"ISO-10303-21; made up", "made-up.step", &|_| None).map(|m| m.tris.len());
        assert_eq!(read, Err(MISSING.to_string()));
        assert!(!available() && needs_engine("made-up.step") && crate::component::broken(c.kind));
        assert_eq!(super::read(b"ISO-10303-21; made up", "made-up.step", &|_| None).map(|m| m.tris.len()), Err(MISSING.to_string()));
    }

    /// Every STEP, IGES and BREP under `EYECANSEE_STEP` read with the engine in `EYECANSEE_OCCT`
    /// and drawn into `EYECANSEE_STEP_OUT` (PNG), with times.
    #[test]
    #[ignore = "needs the CAD engine and models: EYECANSEE_OCCT, EYECANSEE_STEP"]
    fn occt_live() {
        let (Ok(dir), Ok(out)) = (std::env::var("EYECANSEE_STEP"), std::env::var("EYECANSEE_STEP_OUT")) else { return };
        let mut failed = Vec::new();
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !occt_name(&name) {
                continue;
            }
            let bytes = std::fs::read(f.path()).unwrap();
            let t = std::time::Instant::now();
            match read(&bytes, &name, &|_| None) {
                Ok(m) => {
                    let read = t.elapsed();
                    let img = crate::render3d::render(&m, &Default::default(), 800, 600, 2);
                    println!("{name}: {} triangles, {} coloured, read {read:.0?}", m.tris.len(), !m.colors.is_empty());
                    img.save(format!("{out}/{name}.png")).unwrap();
                }
                Err(e) => {
                    println!("{name}: ERROR {e}");
                    failed.push(name);
                }
            }
        }
        println!("failed: {failed:?}");
    }

    /// The local path the engine gets for `name` under `dir`, as the viewer forms it (`local`).
    #[cfg(windows)]
    fn local_of(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        local(&op, name)
    }

    /// Doubt DC2 of the audit of 27/11: the engine gets a local file by the path of the source,
    /// whose root OpenDAL makes canonical, `\\?\C:\…` on Windows. In that form a path of more
    /// than 260 characters opens (`occt_long_path_live`); in the plain form it did not.
    #[cfg(windows)]
    #[test]
    fn a_local_path_for_the_engine_is_verbatim() {
        let dir = std::env::temp_dir();
        let file = local_of(&dir, "model.step").unwrap();
        assert!(file.to_string_lossy().starts_with(r"\\?\"), "{}", file.display());
    }

    /// Doubt DC2 of the audit of 27/11, on Windows: the STEP in `EYECANSEE_STEP_FILE`, copied to a
    /// path of over 260 characters and read as the viewer reads a local file (`local`,
    /// `from_file`), with the engine in `EYECANSEE_OCCT`. The same path in the plain form is
    /// tried too and only printed: on 4/12 on Windows 11 it gave "not a STEP file, or damaged".
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the CAD engine and a model: EYECANSEE_OCCT, EYECANSEE_STEP_FILE"]
    fn occt_long_path_live() {
        let Ok(model) = std::env::var("EYECANSEE_STEP_FILE") else { return };
        let top = std::env::temp_dir().join(format!("eyecansee-occt-long-{}", std::process::id()));
        let folders: Vec<String> = (0..6).map(|i| format!("{i}-a-folder-with-a-long-name-to-pass-the-old-limit")).collect();
        let dir = folders.iter().fold(top.clone(), |d, f| d.join(f));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&model, dir.join("model.step")).unwrap();
        let bytes = std::fs::read(dir.join("model.step")).unwrap();
        let file = local_of(&top, &format!("{}/model.step", folders.join("/"))).unwrap();
        let plain = dir.join("model.step");
        let read_as = |f: &PathBuf| from_file(Some(f.clone()), || read(&bytes, "model.step", &|_| None).map(|m| m.tris.len()));
        let (read, read_plain) = (read_as(&file), read_as(&plain));
        std::fs::remove_dir_all(&top).unwrap();
        println!("{} characters: {read:?}; plain {}: {read_plain:?}", file.as_os_str().len(), plain.as_os_str().len());
        assert!(file.as_os_str().len() > 260);
        assert!(read.as_ref().is_ok_and(|n| *n > 0), "{read:?}");
    }

    /// The tests below make copies under the same names: one at a time.
    static COPIES: Mutex<()> = Mutex::new(());

    /// Audit 6.7: the copy for the engine goes to the temporary folder, which every user of the
    /// computer can list, with the permissions of any new file (readable by all). Only its owner
    /// must be able to read it.
    #[test]
    #[cfg(unix)]
    fn audit_6_7_temp_copy_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let _one = COPIES.lock().unwrap_or_else(|e| e.into_inner());
        let copy = temp_copy(b"ISO-10303-21;", "step").unwrap();
        let mode = std::fs::metadata(&copy.0).unwrap().permissions().mode() & 0o777;
        println!("{}: permissions {mode:o}", copy.0.display());
        assert_eq!(mode & 0o077, 0, "permissions {mode:o}");
    }

    /// Audit 6.7: the name of the copy can be worked out before it is made (the process number
    /// and a count from zero) and it is written with `fs::write`, which follows a link already
    /// there: someone else on the computer who leaves links under those names gets the model
    /// written over the file of ours they point to. The copy must never go through a link.
    #[test]
    #[cfg(unix)]
    fn audit_6_7_temp_copy_follows_no_link() {
        let _one = COPIES.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir();
        let ours = dir.join(format!("eyecansee-audit-ours-{}", std::process::id()));
        std::fs::write(&ours, b"ours").unwrap();
        // The next names, wherever the count has got to in this run of the tests.
        let links: Vec<PathBuf> = (0..16).map(|n| dir.join(format!("eyecansee-cad-{}-{n}.step", std::process::id()))).collect();
        for link in &links {
            std::os::unix::fs::symlink(&ours, link).unwrap();
        }
        let copy = temp_copy(b"the model", "step");
        let after = std::fs::read(&ours).unwrap();
        println!("{:?}: our file now holds {:?}", copy.as_ref().map(|c| c.0.display().to_string()), String::from_utf8_lossy(&after));
        drop(copy);
        for link in &links {
            let _ = std::fs::remove_file(link);
        }
        let _ = std::fs::remove_file(&ours);
        assert_eq!(after, b"ours", "the copy was written through a link, over another file");
    }

    /// A model read with its local file gives the engine that file, with no copy, until the
    /// reading ends (also with a panic): a model from a phone read next on the same thread gets a
    /// copy, and so does another file read meanwhile (not the same size).
    #[test]
    fn local_file_only_while_reading() {
        let _one = COPIES.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("eyecansee-occt-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("model.step");
        std::fs::write(&file, b"ISO-10303-21;").unwrap();
        let given = |bytes: &[u8]| engine_file(bytes, "model.step", None).map(|(p, copy)| (p == file, copy.is_some())).unwrap();
        let inside = from_file(Some(file.clone()), || [given(b"ISO-10303-21;"), given(b"another picture")]);
        let after = given(b"ISO-10303-21;");
        let _ = std::panic::catch_unwind(|| from_file(Some(file.clone()), || panic!("broken model")));
        let after_panic = given(b"ISO-10303-21;");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(inside, [(true, false), (false, true)]);
        assert_eq!((after, after_panic), ((false, true), (false, true)));
    }

    /// The pretend engine of `occt_engine`'s tests: it runs the model it is given as a shell script.
    #[cfg(target_os = "linux")]
    pub(crate) fn fake(dir: &std::path::Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let program = dir.join(crate::occt_engine::PROGRAM);
        std::fs::write(&program, "#!/bin/sh\n. \"$2\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        // ETXTBSY for a moment while another test's thread starts a program (`occt_engine::tests`).
        let wait = crate::test_wait::Wait::within(60);
        loop {
            wait.check(|| format!("{} not busy any more", program.display()));
            match std::process::Command::new(&program).args(["0", "/dev/null"]).status() {
                Ok(_) => break,
                Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => panic!("{e}"),
            }
        }
        program
    }

    /// A model read by the engine becomes the viewer's mesh, Z up, with its colour.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_engines_model_is_the_viewers() {
        let dir = crate::test_folders::Scratch::new("eyecansee-occt-mesh");
        // A triangle (0,0,0) (1,0,0) (0,1,0), red, as the engine writes it (octal escapes).
        let script = "echo 'eyecansee-occt-engine 1'\nprintf 'ok 3 1 1\\n'\n\
            printf '\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000'\n\
            printf '\\000\\000\\200\\077\\000\\000\\000\\000\\000\\000\\000\\000'\n\
            printf '\\000\\000\\000\\000\\000\\000\\200\\077\\000\\000\\000\\000'\n\
            printf '\\000\\000\\000\\000\\001\\000\\000\\000\\002\\000\\000\\000\\377\\000\\000'\n";
        let m = read_with(Some(fake(&dir)), Use::Viewer, Duration::from_secs(60), script.as_bytes(), "part.step", &|_| None).unwrap();
        assert_eq!((m.tris.len(), m.colors.len()), (1, 1));
        assert_eq!(m.colors[0], [255, 0, 0]);
    }

    /// What cannot be drawn is said as the engine's errors are: a BREP running to
    /// infinity (the engine not even asked), an empty model, points too far apart.
    #[test]
    fn nothing_to_draw() {
        use crate::occt_engine::{endless, no_surfaces};
        let huge = format!("\nCASCADE Topology V1\n1 0 -{}.0\n", "2".repeat(104));
        assert_eq!(read_with(None, Use::Viewer, Duration::from_secs(1), huge.as_bytes(), "a.brep", &|_| None).err(), Some(endless()));
        assert_eq!(mesh(Raw::default()).err(), Some(no_surfaces()));
        let far = Raw { pos: vec![[-3e38, 0.0, 0.0], [3e38, 0.0, 0.0], [0.0, 3e38, 0.0]], tris: vec![[0, 1, 2]], colors: None };
        assert_eq!(mesh(far).err(), Some(endless()));
    }

    /// Without the engine, the error the grid and the viewer know (`MISSING`), as with the library.
    #[test]
    fn without_the_engine() {
        assert_eq!(read_with(None, Use::Viewer, Duration::from_secs(1), b"ISO-10303-21;", "a.step", &|_| None).err().as_deref(), Some(MISSING));
    }

    /// The time of the pretend engine begins once `file` has `lines` lines (`occt_engine::WORKING`).
    #[cfg(target_os = "linux")]
    fn from_line(file: &std::path::Path, lines: usize) {
        let file = file.to_path_buf();
        let written = move || std::fs::read_to_string(&file).is_ok_and(|s| s.ends_with('\n') && s.lines().count() >= lines);
        crate::occt_engine::WORKING.set(Some(Box::new(written)));
    }

    /// A model from a phone or a server goes to a copy for the engine: the copy is deleted also
    /// when the engine is stopped for its time.
    #[cfg(target_os = "linux")]
    #[test]
    fn copy_deleted_after_the_time() {
        let _one = COPIES.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::test_folders::Scratch::new("eyecansee-occt-copy-time");
        let seen = dir.join("seen");
        let script = format!("echo 'eyecansee-occt-engine 1'\necho \"$2\" > '{}'\nexec sleep 600\n", seen.display());
        from_line(&seen, 1);
        let e = read_with(Some(fake(&dir)), Use::Thumbnail, Duration::from_millis(500), script.as_bytes(), "part.step", &|_| None);
        crate::occt_engine::WORKING.set(None);
        assert_eq!(e.err(), Some(crate::occt_engine::timeout(Duration::from_millis(500))));
        let copy = PathBuf::from(std::fs::read_to_string(&seen).unwrap().trim_end());
        assert!(copy.file_name().unwrap().to_string_lossy().starts_with(&temp_prefix()), "{}", copy.display());
        assert!(!copy.exists(), "{} left", copy.display());
    }

    /// A model whose thumbnail took longer than its time does not start the engine again at the next
    /// visit of its folder, and says the same; the viewer still reads it, and so does the
    /// thumbnail once it is another file.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_thumbnail_out_of_time_is_not_tried_again() {
        let _one = COPIES.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::test_folders::Scratch::new("eyecansee-occt-thumbnail-time");
        let (engine, seen) = (fake(&dir), dir.join("seen"));
        let script = format!("echo 'eyecansee-occt-engine 1'\necho started >> '{}'\nexec sleep 600\n", seen.display());
        let wait = Duration::from_millis(500);
        let lines = || std::fs::read_to_string(&seen).map_or(0, |s| s.lines().count());
        let started = |use_: Use, script: &str| {
            // One that is not started again is not waited for either.
            from_line(&seen, lines() + 1);
            assert_eq!(read_with(Some(engine.clone()), use_, wait, script.as_bytes(), "part.step", &|_| None).err(), Some(crate::occt_engine::timeout(wait)));
            crate::occt_engine::WORKING.set(None);
            lines()
        };
        assert_eq!([started(Use::Thumbnail, &script), started(Use::Thumbnail, &script)], [1, 1]);
        assert_eq!(started(Use::Viewer, &script), 2);
        assert_eq!(started(Use::Thumbnail, &format!("{script}# changed\n")), 3);
    }

    /// What a model is read for, while it is read, and back after (also with a panic).
    #[test]
    fn use_while_reading() {
        let inside = from_file_as(None, Use::Thumbnail, || (USE.get(), from_file(None, || USE.get()), USE.get()));
        let _ = std::panic::catch_unwind(|| from_file_as(None, Use::Batch, || panic!("broken model")));
        assert_eq!((inside, USE.get()), ((Use::Thumbnail, Use::Viewer, Use::Thumbnail), Use::Viewer));
    }
}
