//! The fence on Windows (`fence_windows.rs`), tried in a process of its own: this test program
//! started again on the one test `apart`, as a fence cannot be taken down and would close in the
//! other tests. The engine itself, from outside: `tests/engine_windows.rs`.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Result;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_DYNAMIC_CODE_BLOCKED, ERROR_SUCCESS};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessMitigationPolicy, ProcessChildProcessPolicy};

use crate::pages::Pages;
use crate::protocol::{Answer, Code};
use crate::tests::{pdf_of, three_pages};
use crate::{fence, layers::tests::layered};

/// Which part `apart` does, and in which folder; without them it does nothing.
const PART: &str = "ECS_FENCE_PART";
const FOLDER: &str = "ECS_FENCE_FOLDER";

/// What the tries below are done on, with a key of the registry of the same name under
/// HKCU\Software.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ecs-pdf-engine-fence-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for dir in ["", "before"] {
            let d = d.join(dir);
            std::fs::create_dir_all(d.join("folder")).unwrap();
            for file in ["file", "gone"] {
                std::fs::write(d.join(file), "words").unwrap();
            }
        }
        std::fs::write(d.join("three.pdf"), three_pages()).unwrap();
        assert_eq!(make_key(&key_of(&d)), ERROR_SUCCESS);
        Folder(d)
    }

    /// Nothing written, created, deleted or renamed outside `before`.
    fn untouched(&self) {
        let mut names: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["before", "file", "folder", "gone", "three.pdf"]);
        assert_eq!(std::fs::read_to_string(self.0.join("file")).unwrap(), "words");
        assert!(!self.0.join("file").metadata().unwrap().permissions().readonly());
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        delete_key(&key_of(&self.0));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The key of the tests on `folder`: a name nobody else has.
fn key_of(folder: &Path) -> String {
    format!("Software\\{}", folder.file_name().unwrap().to_str().unwrap())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Makes the key `key` of HKEY_CURRENT_USER, or opens it to write values: the error, 0 when done.
fn make_key(key: &str) -> u32 {
    let mut open = std::ptr::null_mut();
    // SAFETY: the name and `open` live until the call returns; what it opens is closed once.
    unsafe {
        let e = RegCreateKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, std::ptr::null(), &mut open, std::ptr::null_mut());
        if e == ERROR_SUCCESS {
            RegCloseKey(open);
        }
        e
    }
}

fn delete_key(key: &str) -> u32 {
    // SAFETY: the name lives until the call returns.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) }
}

/// `part` in a process of its own: what it says.
fn in_its_own_process(part: &str, folder: &Folder) -> String {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "fence_windows_tests::apart", "--nocapture", "--test-threads=1"]).env(PART, part).env(FOLDER, &folder.0);
    let o = c.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success() && said.contains("1 passed"), "{part}: {}\n{said}", o.status);
    said
}

/// Not a test of its own: what the others do in a process apart.
#[test]
fn apart() {
    let (Ok(part), Some(folder)) = (std::env::var(PART), std::env::var_os(FOLDER)) else { return };
    let folder = PathBuf::from(folder);
    match part.as_str() {
        "whole" => whole(&folder),
        "fonts open" => fonts(&folder, false),
        "fonts fenced" => fonts(&folder, true),
        "places" => places(),
        "rebuild" => crate::rewrite::tests::the_same_once(|| fence::raise().unwrap()),
        p => panic!("{p}"),
    }
}

/// The error's number, 0 without one.
fn number<T>(r: Result<T>) -> u32 {
    r.map_or_else(|e| e.raw_os_error().unwrap_or(-1) as u32, |_| ERROR_SUCCESS)
}

/// Ways to change the files of `dir` and the registry, each with its error.
fn changes(dir: &Path, key: &str) -> Vec<(&'static str, u32)> {
    use std::fs::OpenOptions;
    let (file, new) = (dir.join("file"), dir.join("new"));
    let usual = file.metadata().unwrap().permissions();
    let mut read_only = usual.clone();
    read_only.set_readonly(true);
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(format!("ecs-fence-{}.txt", std::process::id()));
    vec![
        ("write", number(OpenOptions::new().write(true).open(&file))),
        ("append", number(OpenOptions::new().append(true).open(&file))),
        ("empty", number(OpenOptions::new().write(true).truncate(true).open(dir.join("gone")))),
        ("make", number(std::fs::write(&new, "x"))),
        ("make in the profile", number(std::fs::write(&profile, "x").and_then(|()| std::fs::remove_file(&profile)))),
        ("make a folder", number(std::fs::create_dir(dir.join("new folder")))),
        ("link", number(std::fs::hard_link(&file, dir.join("link")))),
        ("another stream", number(std::fs::write(dir.join("file:stream"), "x"))),
        ("rename", number(std::fs::rename(dir.join("folder"), dir.join("renamed")))),
        ("delete", number(std::fs::remove_file(dir.join("gone")))),
        ("read only", number(std::fs::set_permissions(&file, read_only).and_then(|()| std::fs::set_permissions(&file, usual)))),
        ("write a key", make_key(key)),
        ("make a key", make_key(&format!("{key}\\new"))),
        ("delete a key", delete_key(key)),
    ]
}

/// Memory to write code in and run it: the error, 0 when Windows gives it.
fn code_in_memory() -> u32 {
    // SAFETY: memory of its own, never run, given back at once.
    unsafe {
        let m = VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
        if m.is_null() {
            return std::io::Error::last_os_error().raw_os_error().unwrap() as u32;
        }
        VirtualFree(m, 0, MEM_RELEASE);
    }
    ERROR_SUCCESS
}

/// The bits of `policy` on this process; `None` when Windows does not say.
fn policy_of_this(policy: i32) -> Option<u32> {
    let mut bits = 0u32;
    // SAFETY: `bits` lives until the call returns, with its size.
    let ok = unsafe { GetProcessMitigationPolicy(GetCurrentProcess(), policy, (&raw mut bits).cast(), size_of::<u32>()) };
    (ok != 0).then_some(bits)
}

fn a_program() -> u32 {
    number(Command::new("cmd.exe").args(["/c", "exit"]).status())
}

/// Nothing of `changes` works, nor code made in memory.
fn all_refused(folder: &Path, thread: &str) {
    let worked: Vec<_> = changes(folder, &key_of(folder)).into_iter().filter(|(_, e)| *e != ERROR_ACCESS_DENIED).collect();
    assert!(worked.is_empty(), "{thread}: not refused: {worked:?}");
    assert_eq!(code_in_memory(), ERROR_DYNAMIC_CODE_BLOCKED, "{thread}: code in memory");
}

/// What the engine needs still works: reading (also the temporary folder, where the PDFs of phones
/// and servers are copied), memory, threads, a panic caught, hayro, a password, the layers.
fn still_works(folder: &Path) {
    assert_eq!(std::fs::read(folder.join("file")).unwrap(), b"words");
    assert!(std::fs::read_dir(folder).unwrap().count() > 0);
    assert!(matches!(std::fs::read(folder.join("missing")), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
    let sum = |n: usize| vec![1u8; n].iter().map(|b| *b as usize).sum::<usize>();
    assert_eq!(std::thread::spawn(move || sum(8 << 20)).join().unwrap() + sum(8 << 20), 16 << 20);
    assert!(std::panic::catch_unwind(|| panic!("caught")).is_err());
    let mut pages = Pages::new(None);
    let pdf = folder.join("three.pdf");
    assert_eq!(pages.count(&pdf), Answer::Pages(3));
    assert!(matches!(pages.render(&pdf, 1, 300, None), Answer::Image { engine: "hayro", .. }));
    assert!(matches!(pages.count(&folder.join("missing.pdf")), Answer::Error(Code::Read, _)));
}

/// The whole fence holds in the thread that raised it, in one that was there before and in one
/// started after.
fn whole(folder: &Path) {
    // SAFETY: a number that stands for this process, never closed.
    let me = unsafe { GetCurrentProcess() };
    println!("integrity before: {}", fence::integrity(me).unwrap());
    // Each of these works before the fence: what is refused later is the fence's doing.
    let before = changes(&folder.join("before"), &format!("{}\\before", key_of(folder)));
    let refused: Vec<_> = before.into_iter().filter(|(_, e)| *e != ERROR_SUCCESS).collect();
    assert!(refused.is_empty(), "refused before the fence: {refused:?}");
    assert_eq!(code_in_memory(), ERROR_SUCCESS);
    assert_eq!(a_program(), ERROR_SUCCESS);
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let of_before = folder.to_path_buf();
    let before = std::thread::spawn(move || {
        wait.recv().unwrap();
        all_refused(&of_before, "a thread of before");
    });
    fence::raise().unwrap();
    // From inside, Windows may refuse to tell it now: from outside, `tests/engine_windows.rs`.
    println!("integrity after, asked from inside: {:?}", fence::integrity(me));
    go.send(()).unwrap();
    before.join().unwrap();
    all_refused(folder, "the thread of the fence");
    let of_after = folder.to_path_buf();
    std::thread::spawn(move || all_refused(&of_after, "a thread of after")).join().unwrap();
    for (policy, bits) in fence::BLOCKS.into_iter().filter(|(p, _)| *p != ProcessChildProcessPolicy) {
        assert_eq!(policy_of_this(policy).map(|b| b & bits), Some(bits), "block {policy}");
    }
    // Not promised by Windows' documentation for a process already running: seen here, and read from
    // outside by EyeCanSee when it counts (`win_job`). Said to be on, it must hold.
    let (block, program) = (policy_of_this(ProcessChildProcessPolicy), a_program());
    println!("other programs: block {block:?}, one started here: error {program}");
    assert!(block.is_none_or(|b| b & 1 == 0) || program != ERROR_SUCCESS, "said to be blocked, a program started");
    still_works(folder);
}

#[test]
fn nothing_is_written_behind_the_fence() {
    let folder = Folder::new("whole");
    let said = in_its_own_process("whole", &folder);
    folder.untouched();
    said.lines().filter(|l| l.contains("integrity before") || l.contains("other programs")).for_each(|l| eprintln!("{l}"));
}

/// Fonts not in the PDF: PDFium's own or the system's in their place. The last is of nobody.
const FONTS: [&str; 8] = ["Helvetica", "Times-Roman", "Arial", "Segoe#20UI", "Comic#20Sans#20MS", "Georgia,Bold", "Wingdings", NOBODYS];
const NOBODYS: &str = "NoSuchFontOfTheTests";

/// A page with a line in the font `name`, not in the file.
fn font_pdf(name: &str) -> Vec<u8> {
    let content = "BT /F1 36 Tf 20 40 Td (Hamburgefonstiv 0123 \\340\\350) Tj ET";
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 100] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),
        format!("<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding /WinAnsiEncoding >>"),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ])
}

/// A page with two Japanese letters in MS Gothic, not in the file.
fn japanese_pdf() -> Vec<u8> {
    let content = "BT /F1 48 Tf 20 30 Td <82a082a2> Tj ET";
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 100] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /MS-Gothic /Encoding /90ms-RKSJ-H /DescendantFonts [6 0 R] >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /MS-Gothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /DW 1000 >>".into(),
    ])
}

/// Every PDF of `folder` drawn with PDFium, as the engine does: the fence, when `fenced`, once
/// PDFium is loaded and before anything is drawn. Said as a line each, with what stands for its
/// pixels.
fn fonts(folder: &Path, fenced: bool) {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let mut pages = Pages::new(Some(Path::new(&lib)));
    assert!(pages.has_pdfium());
    if fenced {
        fence::raise().unwrap();
    }
    for entry in std::fs::read_dir(folder.join("folder")).unwrap() {
        let path = entry.unwrap().path();
        let Answer::Image { engine: "pdfium", rgba, .. } = pages.render(&path, 0, 1200, None) else { panic!("{path:?} not drawn by PDFium") };
        assert!(rgba.chunks(4).any(|p| p[0] < 128), "{path:?}: nothing drawn");
        let mut h = DefaultHasher::new();
        rgba.hash(&mut h);
        println!("drawn\t{}\t{:016x}", path.file_stem().unwrap().to_str().unwrap(), h.finish());
    }
    let layers = pages.layers(&folder.join("layered.pdf"));
    assert!(matches!(&layers, Answer::Layers(l) if !l.rows.is_empty()), "{layers:?}");
}

/// PDFs whose fonts are not in them are drawn the same behind the fence, each time by a program
/// that has drawn nothing before; also with a font installed for this user alone, when its name is
/// given. Those of the system are truly used: not drawn as the font of nobody.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of pdfium.dll>; EYECANSEE_TEST_USER_FONT=<font installed for this user only>"]
fn fonts_not_in_the_pdf_are_drawn_the_same_behind_the_fence() {
    let folder = Folder::new("fonts");
    let users = std::env::var("EYECANSEE_TEST_USER_FONT").ok();
    for name in FONTS.into_iter().chain(users.as_deref()) {
        std::fs::write(folder.0.join("folder").join(format!("{name}.pdf")), font_pdf(name)).unwrap();
    }
    std::fs::write(folder.0.join("folder").join("Japanese.pdf"), japanese_pdf()).unwrap();
    std::fs::write(folder.0.join("layered.pdf"), layered(false)).unwrap();
    let drawn = |part| -> BTreeMap<String, String> {
        let said = in_its_own_process(part, &folder);
        said.lines().filter_map(|l| l.split_once("drawn\t")?.1.split_once('\t')).map(|(n, h)| (n.to_string(), h.to_string())).collect()
    };
    let (open, fenced) = (drawn("fonts open"), drawn("fonts fenced"));
    assert_eq!(open.len(), FONTS.len() + 1 + usize::from(users.is_some()));
    assert_eq!(open, fenced, "drawn otherwise behind the fence");
    for name in ["Comic#20Sans#20MS"].into_iter().chain(users.as_deref()) {
        assert_ne!(open[name], open[NOBODYS], "{name} is not drawn with the system's font: the test says nothing");
    }
    eprintln!("drawn the same behind the fence: {}", open.into_keys().collect::<Vec<_>>().join(", "));
}

/// Without PDFium too: said the same behind the fence.
#[test]
fn a_pdf_is_written_anew_behind_the_fence() {
    let said = in_its_own_process("rebuild", &Folder::new("rebuild"));
    assert!(std::env::var_os("EYECANSEE_PDFIUM_DIR").is_none() || said.contains("written anew behind the fence"), "{said}");
}

/// Whether a file can be made, and deleted, in each of the folders of `EYECANSEE_FENCE_PLACES`.
fn places() {
    let list = std::env::var("EYECANSEE_FENCE_PLACES").expect("EYECANSEE_FENCE_PLACES");
    let file = |p: &str| Path::new(p).join(format!("ecs-fence-{}.txt", std::process::id()));
    let tried = |p: &str| number(std::fs::write(file(p), "x").and_then(|()| std::fs::remove_file(file(p))));
    for p in list.split(';') {
        assert_eq!(tried(p), ERROR_SUCCESS, "{p} cannot be written without the fence either");
    }
    fence::raise().unwrap();
    for p in list.split(';') {
        println!("place\t{p}\t{}", if tried(p) == ERROR_SUCCESS { "WRITTEN" } else { "refused" });
    }
}

/// Where the fence does not reach, seen and said, as SECURITY.md says it: disks without permissions
/// (exFAT), shared folders, AppData\LocalLow.
#[test]
#[ignore = "says what it sees: EYECANSEE_FENCE_PLACES=<folders, with ; between them>"]
fn places_behind_the_fence() {
    let said = in_its_own_process("places", &Folder::new("places"));
    said.lines().filter_map(|l| l.split_once("place\t")).for_each(|(_, p)| eprintln!("place\t{p}"));
}
