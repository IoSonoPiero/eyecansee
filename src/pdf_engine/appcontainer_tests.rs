//! The box of the PDF engine on Windows (`appcontainer.rs`): what a program in it cannot do (read the
//! user's files, reach the network), what Windows says of it, and the start outside it when it
//! cannot be made. Programs of Windows stand in for the engine (`cmd.exe`, `curl.exe`); the real
//! engine in the tests `#[ignore]`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LUID, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::DeleteAppContainerProfile;
use windows_sys::Win32::Security::{
    CreateWellKnownSid, DACL_SECURITY_INFORMATION, EqualSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_MAX_SID_SIZE,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_APPCONTAINER_INFORMATION, TOKEN_GROUPS, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenAppContainerSid, TokenCapabilities, TokenIntegrityLevel,
    TokenIsAppContainer, WinCreatorOwnerRightsSid, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_PRIVILEGES, TokenPrivileges,
};
use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::appcontainer::{self, NAME, Sid};
use super::container::{self, Process};
use super::{Engine, IDLE, WAIT};

/// What Windows says of the token of a process.
#[derive(Debug, PartialEq, Eq)]
struct Token {
    /// In an AppContainer.
    boxed: bool,
    /// Ours (`NAME`).
    ours: bool,
    capabilities: u32,
    integrity: u32,
}

/// Low integrity, as a number.
const LOW: u32 = 0x1000;

fn token_of(process: HANDLE) -> Token {
    let mut token = std::ptr::null_mut();
    // SAFETY: an open handle of our child; the token is closed below.
    assert_ne!(unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }, 0, "{}", std::io::Error::last_os_error());
    // Aligned as the pointers in what Windows writes want.
    let ask = |class: TOKEN_INFORMATION_CLASS, buffer: &mut [u64]| {
        let mut len = 0;
        // SAFETY: the buffer with its size.
        let ok = unsafe { GetTokenInformation(token, class, buffer.as_mut_ptr().cast(), size_of_val(buffer) as u32, &mut len) };
        assert_ne!(ok, 0, "class {class}: {}", std::io::Error::last_os_error());
    };
    let mut buffer = vec![0u64; 512];
    ask(TokenIsAppContainer, &mut buffer);
    let boxed = buffer[0] as u32 != 0;
    ask(TokenCapabilities, &mut buffer);
    // SAFETY: what Windows wrote, read in the buffer that holds it.
    let capabilities = unsafe { (*buffer.as_ptr().cast::<TOKEN_GROUPS>()).GroupCount };
    ask(TokenIntegrityLevel, &mut buffer);
    // SAFETY: as above; a label has a SID with at least one number.
    let integrity = unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        *GetSidSubAuthority(sid, u32::from(*GetSidSubAuthorityCount(sid)) - 1)
    };
    ask(TokenAppContainerSid, &mut buffer);
    let ours_sid = Sid::of(NAME).unwrap();
    // SAFETY: as above; a SID or none.
    let ours = unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer;
        !sid.is_null() && EqualSid(sid, ours_sid.0) != 0
    };
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(token) };
    Token { boxed, ours, capabilities, integrity }
}

fn system32(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32").join(program)
}

/// `cmd` started in the box (not the engine's: a program of Windows, whose folder it may read
/// already) or as it is; all it says, and how it ended.
fn run(cmd: &mut Command, boxed: bool) -> (Option<i32>, String) {
    let mut p = if boxed {
        appcontainer::start(cmd, &Sid::of(NAME).unwrap(), &system32("")).unwrap()
    } else {
        Process::from(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap())
    };
    assert_eq!(p.boxed, boxed);
    drop(p.stdin.take());
    let mut out = String::new();
    p.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    (p.wait().unwrap().code(), out)
}

/// The command line as the C runtime reads it back: quoted only when it must be, the program always.
#[test]
fn arguments_are_quoted_as_windows_reads_them() {
    let line = appcontainer::quoted(&[r"C:\a b\e.exe", "x", "a b", "a\"b", r"c\\", r"d\ e\", ""]);
    assert_eq!(line, r#""C:\a b\e.exe" x "a b" "a\"b" c\\ "d\ e\\" """#);
}

/// The profile, on a computer that has none, asked for by many at once (as these tests do on GitHub's
/// computers): made for all. Windows refused some. A box of the test's own, taken away each time:
/// that ends the programs just started in other boxes, so it runs alone.
#[test]
#[ignore = "alone: boxes made and taken away disturb the other tests' boxes"]
fn many_at_once_make_the_profile() {
    let name = format!("EyeCanSee.Test{}", std::process::id());
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    for _ in 0..10 {
        let together = std::sync::Barrier::new(8);
        let made: Vec<Result<(), String>> = std::thread::scope(|s| {
            let asked: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        together.wait();
                        Sid::of(&name).map(drop)
                    })
                })
                .collect();
            asked.into_iter().map(|t| t.join().unwrap()).collect()
        });
        // SAFETY: a NUL-terminated name, of a box only this test makes.
        let gone = unsafe { DeleteAppContainerProfile(wide.as_ptr()) };
        assert!(made.iter().all(Result::is_ok), "{made:?}");
        assert_eq!(gone, 0, "the test's profile is left: {gone:#x}");
    }
}

/// A file of the user's: read as it is, not from the box.
#[test]
fn a_program_in_the_box_reads_none_of_the_users_files() {
    let dir = crate::test_folders::Scratch::new("eyecansee-box-files");
    let file = dir.join("secret.txt");
    std::fs::write(&file, "made-up words of the test").unwrap();
    let mut cmd = Command::new(system32("cmd.exe"));
    cmd.args(["/d", "/c", "type"]).arg(&file);
    let (code, out) = run(&mut cmd, false);
    assert_eq!((code, out.trim()), (Some(0), "made-up words of the test"), "not read without the box either");
    let (code, out) = run(&mut cmd, true);
    eprintln!("from the box: {code:?} {out:?}");
    assert_ne!(code, Some(0), "read from the box: {out:?}");
    assert!(!out.contains("made-up"));
}

/// A server on this computer: reached as it is, not from the box; and one outside, when the test is
/// given its address (`EYECANSEE_TEST_URL`, which answers as it is).
#[test]
fn a_program_in_the_box_reaches_no_network() {
    let curl = system32("curl.exe");
    if !curl.is_file() {
        crate::test_skip::skip("no curl.exe in this Windows");
        return;
    }
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    {
        let calls = calls.clone();
        // Each call taken and closed at once: curl says the reply was empty or cut (52, 56).
        std::thread::spawn(move || {
            for _ in server.incoming() {
                calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
    }
    let curl_to = |url: &str| {
        let mut c = Command::new(&curl);
        c.args(["-s", "-o", "NUL", "--connect-timeout", "5", "-m", "10", url]);
        c
    };
    let (code, _) = run(&mut curl_to(&url), false);
    eprintln!("this computer without the box: curl {code:?}");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "not reached without the box either");
    let (code, _) = run(&mut curl_to(&url), true);
    eprintln!("this computer from the box: curl {code:?}");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "reached from the box");
    assert!(code.is_some_and(|c| c != 0 && c != 52 && c != 56), "curl {code:?}");
    if let Ok(outside) = std::env::var("EYECANSEE_TEST_URL") {
        let (code, _) = run(&mut curl_to(&outside), false);
        assert_eq!(code, Some(0), "{outside} not reached without the box either");
        let (code, _) = run(&mut curl_to(&outside), true);
        eprintln!("{outside} from the box: curl {code:?}");
        assert_ne!(code, Some(0), "{outside} reached from the box");
    }
}

/// A command line of Windows that waits for its input to end.
fn waiting() -> Command {
    let mut c = Command::new(system32("cmd.exe"));
    c.args(["/d", "/q"]);
    c
}

/// Windows says the boxed program is in our AppContainer, without a single capability (the network's
/// are capabilities), at low integrity.
#[test]
fn the_box_has_no_capability() {
    let mut p = appcontainer::start(&waiting(), &Sid::of(NAME).unwrap(), &system32("")).unwrap();
    let token = token_of(p.as_raw_handle());
    p.stdin.as_mut().unwrap().write_all(b"exit\r\n").unwrap();
    p.wait().unwrap();
    assert_eq!(token, Token { boxed: true, ours: true, capabilities: 0, integrity: LOW });
    let mut plain = Process::from(waiting().stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap());
    let token = token_of(plain.as_raw_handle());
    drop(plain.stdin.take());
    plain.wait().unwrap();
    assert!(!token.boxed && !token.ours, "{token:?}");
}

/// `folder` with permissions its owner cannot change: only reading, running and deleting, for the
/// owner and nobody else.
fn locked(folder: &Path) {
    let mut sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
    let mut len = SECURITY_MAX_SID_SIZE;
    // SAFETY: the buffer with its size.
    assert_ne!(unsafe { CreateWellKnownSid(WinCreatorOwnerRightsSid, std::ptr::null_mut(), sid.as_mut_ptr().cast(), &mut len) }, 0);
    let access = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_GENERIC_READ | FILE_GENERIC_EXECUTE | DELETE | FILE_DELETE_CHILD,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W { pMultipleTrustee: std::ptr::null_mut(), MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE, TrusteeForm: TRUSTEE_IS_SID, TrusteeType: TRUSTEE_IS_UNKNOWN, ptstrName: sid.as_mut_ptr().cast() },
    };
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut acl = std::ptr::null_mut();
    // SAFETY: one entry, a new list of Windows' freed after it is set; a NUL-terminated name.
    unsafe {
        assert_eq!(SetEntriesInAclW(1, &access, std::ptr::null(), &mut acl), ERROR_SUCCESS);
        let e = SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), acl, std::ptr::null());
        LocalFree(acl.cast());
        assert_eq!(e, ERROR_SUCCESS);
    }
}

/// Whether this process has the right to set any permission enabled (SeRestorePrivilege: an SSH
/// session of an administrator has it), so that no folder is locked to it.
fn may_change_any_permission() -> bool {
    let mut restore = LUID::default();
    let name: Vec<u16> = "SeRestorePrivilege".encode_utf16().chain([0]).collect();
    let mut token = std::ptr::null_mut();
    let mut buffer = vec![0u64; 512];
    let mut len = 0;
    // SAFETY: NUL-terminated name; our own token, closed below; the buffer with its size, read as
    // the privileges Windows wrote in it, as many as it says.
    unsafe {
        assert_ne!(LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut restore), 0);
        assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token), 0);
        assert_ne!(GetTokenInformation(token, TokenPrivileges, buffer.as_mut_ptr().cast(), size_of_val(&buffer[..]) as u32, &mut len), 0);
        CloseHandle(token);
        let privileges = buffer.as_ptr().cast::<TOKEN_PRIVILEGES>();
        let all = std::slice::from_raw_parts((&raw const (*privileges).Privileges).cast::<LUID_AND_ATTRIBUTES>(), (*privileges).PrivilegeCount as usize);
        all.iter().any(|p| p.Luid.LowPart == restore.LowPart && p.Luid.HighPart == restore.HighPart && p.Attributes & SE_PRIVILEGE_ENABLED != 0)
    }
}

/// A program in a folder whose permissions cannot be changed cannot be boxed: it starts all the
/// same, outside the box (Piero, 19/12 20:09), and the log says so.
#[test]
fn refused_the_box_the_program_starts_outside_it() {
    if may_change_any_permission() {
        crate::test_skip::skip("this process may change any permission (SeRestorePrivilege, as over SSH): run it as the user");
        return;
    }
    let dir = crate::test_folders::Scratch::new("eyecansee-box-refused");
    let program = dir.join("cmd.exe");
    std::fs::copy(system32("cmd.exe"), &program).unwrap();
    locked(&dir);
    let mut cmd = Command::new(&program);
    cmd.args(["/d", "/q"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let why = appcontainer::boxed(&mut cmd).err().expect("boxed in a locked folder: the test says nothing");
    eprintln!("not boxed: {why}");
    let mut p = container::spawn(&mut cmd, container::boxed).unwrap();
    assert!(!p.boxed);
    assert!(!token_of(p.as_raw_handle()).boxed);
    drop(p.stdin.take());
    assert!(p.wait().unwrap().success());
    std::fs::remove_file(&program).unwrap();
}

/// The real engine, as EyeCanSee starts it: in its box, its job behind it, and it draws there.
fn engine_program() -> PathBuf {
    PathBuf::from(std::env::var_os("EYECANSEE_PDF_ENGINE").expect("EYECANSEE_PDF_ENGINE"))
}

/// What the engine answers to `pages` about a path, asked as protocol 1 does (by the path), in its
/// box or not: a PDF the engine cannot read from the box is the user's file kept from it.
fn pages_by_path(boxed: bool, pdf: &Path) -> String {
    let mut cmd = Command::new(engine_program());
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut p = if boxed { appcontainer::boxed(&mut cmd).unwrap() } else { Process::from(cmd.spawn().unwrap()) };
    let path = pdf.to_str().unwrap();
    write!(p.stdin.as_mut().unwrap(), "pages {}\n{path}", path.len()).unwrap();
    drop(p.stdin.take());
    let mut out = String::new();
    p.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    p.wait().unwrap();
    out.lines().nth(1).unwrap_or_default().to_string()
}

#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_in_its_box_live() {
    let dir = crate::test_folders::Scratch::new("eyecansee-box-live");
    let pdf = dir.join("three pages.pdf");
    std::fs::write(&pdf, super::tests::blank_pdf(3)).unwrap();
    let e: &'static Engine = Box::leak(Box::new(Engine::new(WAIT, IDLE)));
    assert_eq!(e.count(&engine_program(), &pdf), Ok(3));
    assert_eq!(e.draw(&engine_program(), &pdf, 2, 300).unwrap().dimensions(), (212, 300));
    {
        let running = e.running.lock().unwrap();
        let r = running.as_ref().expect("running");
        assert!(r.child.boxed, "not in its box");
        assert!(r.given.is_some(), "protocol 2");
        assert_eq!(token_of(r.child.as_raw_handle()), Token { boxed: true, ours: true, capabilities: 0, integrity: LOW });
        eprintln!("engine in its box, in a job: {}", r.job.is_some());
    }
    assert_eq!(pages_by_path(false, &pdf), "pages 3", "not read by its path without the box either");
    let boxed = pages_by_path(true, &pdf);
    eprintln!("the user's PDF by its path, from the box: {boxed:?}");
    assert!(boxed.starts_with("error read"), "{boxed}");
}

/// The engine published before protocol 2 (8206-1), which reads the PDFs by their paths: it cannot
/// in its box, and is started again outside it, once, where it works as before.
#[test]
#[ignore = "needs the PDF engine of protocol 1: EYECANSEE_PDF_ENGINE_PUBLISHED=<its program>"]
fn pdf_engine_of_protocol_1_outside_its_box_live() {
    let program = PathBuf::from(std::env::var_os("EYECANSEE_PDF_ENGINE_PUBLISHED").expect("EYECANSEE_PDF_ENGINE_PUBLISHED"));
    let dir = crate::test_folders::Scratch::new("eyecansee-box-published");
    let pdf = dir.join("three pages.pdf");
    std::fs::write(&pdf, super::tests::blank_pdf(3)).unwrap();
    let e: &'static Engine = Box::leak(Box::new(Engine::new(WAIT, IDLE)));
    assert_eq!(e.count(&program, &pdf), Ok(3));
    assert_eq!(e.draw(&program, &pdf, 2, 300).unwrap().dimensions(), (212, 300));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
    let running = e.running.lock().unwrap();
    let r = running.as_ref().expect("running");
    assert!(!r.child.boxed && r.given.is_none());
    assert!(!token_of(r.child.as_raw_handle()).boxed);
}

/// A page with a line in the font `name`, not in the file.
fn font_pdf(name: &str) -> Vec<u8> {
    let content = "BT /F1 36 Tf 20 40 Td (Hamburgefonstiv 0123 \\340\\350) Tj ET";
    super::tests::pdf_from(&[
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
    super::tests::pdf_from(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 100] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /MS-Gothic /Encoding /90ms-RKSJ-H /DescendantFonts [6 0 R] >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /MS-Gothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /DW 1000 >>".into(),
    ])
}

/// Fonts not in the PDF: PDFium's own, the system's, and one of nobody's.
const FONTS: [&str; 8] = ["Helvetica", "Times-Roman", "Arial", "Segoe#20UI", "Comic#20Sans#20MS", "Georgia,Bold", "Wingdings", NOBODYS];
const NOBODYS: &str = "NoSuchFontOfTheTests";

/// PDFs whose fonts are not in them are drawn by the engine in its box as outside it (the system's
/// fonts reach it through GDI), also a font installed for this user alone when its name is given.
/// The system's are truly used: not drawn as the font of nobody.
#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>; EYECANSEE_TEST_USER_FONT=<font installed for this user only>; EYECANSEE_TEST_PDF_FOLDER=<PDFs>"]
fn pdf_engine_fonts_in_its_box_live() {
    let dir = crate::test_folders::Scratch::new("eyecansee-box-fonts");
    let users = std::env::var("EYECANSEE_TEST_USER_FONT").ok();
    let mut pdfs: Vec<(String, PathBuf)> = Vec::new();
    for name in FONTS.into_iter().chain(users.as_deref()) {
        pdfs.push((name.to_string(), dir.join(format!("{name}.pdf"))));
        std::fs::write(&pdfs.last().unwrap().1, font_pdf(name)).unwrap();
    }
    pdfs.push(("Japanese".into(), dir.join("Japanese.pdf")));
    std::fs::write(&pdfs.last().unwrap().1, japanese_pdf()).unwrap();
    // And the PDFs of a folder, when it is given (those of the collection whose fonts are not in them).
    if let Some(folder) = std::env::var_os("EYECANSEE_TEST_PDF_FOLDER") {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            pdfs.push((path.file_name().unwrap().to_string_lossy().into_owned(), path));
        }
    }
    let drawn = |e: &'static Engine| -> BTreeMap<String, Vec<u8>> { pdfs.iter().map(|(n, p)| (n.clone(), e.draw(&engine_program(), p, 0, 1200).unwrap().into_raw())).collect() };
    let boxed: &'static Engine = Box::leak(Box::new(Engine::new(WAIT, IDLE)));
    let open: &'static Engine = Box::leak(Box::new(Engine { place: container::unboxed, ..Engine::new(WAIT, IDLE) }));
    let (in_box, outside) = (drawn(boxed), drawn(open));
    assert!(boxed.running.lock().unwrap().as_ref().unwrap().child.boxed);
    assert!(!open.running.lock().unwrap().as_ref().unwrap().child.boxed);
    for (name, pixels) in &outside {
        assert!(in_box[name] == *pixels, "{name} drawn otherwise in the box");
    }
    for name in ["Comic#20Sans#20MS"].into_iter().chain(users.as_deref()) {
        assert!(in_box[name] != in_box[NOBODYS], "{name} is not drawn with the system's font: the test says nothing");
    }
    eprintln!("drawn the same in the box: {}", in_box.into_keys().collect::<Vec<_>>().join(", "));
}
