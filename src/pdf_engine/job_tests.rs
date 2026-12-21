//! The job of the PDF engine on Windows (`win_job`), with this test program in the engine's place:
//! started again on the one test `apart`, which waits for a line before it does its part.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
use windows_sys::Win32::System::JobObjects::{
    IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_NONE, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, DETACHED_PROCESS, GetCurrentProcess, OpenProcess, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, IsWindowVisible};
use windows_sys::core::BOOL;

use super::{Engine, IDLE, WAIT, job};
use crate::win_job::{Job, SCREEN, hold};

/// Which part `apart` does; without it, nothing.
const PART: &str = "EYECANSEE_TEST_JOB_PART";

/// This program again, on `part`.
fn again(part: &str) -> Child {
    let name = format!("{}::apart", module_path!().split_once("::").unwrap().1);
    Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(PART, part)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .unwrap()
}

/// What follows `word` and a space in the lines `child` says.
fn said(child: &mut Child, word: &str) -> String {
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut all = String::new();
    for line in out.lines().map_while(Result::ok) {
        if let Some((_, rest)) = line.split_once(&format!("{word} ")) {
            return rest.to_string();
        }
        all.push_str(&line);
        all.push('\n');
    }
    panic!("no {word:?} in:\n{all}")
}

fn go(child: &mut Child) {
    writeln!(child.stdin.as_mut().unwrap(), "go").unwrap();
}

fn in_a_job(process: HANDLE, job: HANDLE) -> bool {
    let mut is = 0;
    // SAFETY: open handles (no job: any), `is` lives until the call returns.
    assert_ne!(unsafe { IsProcessInJob(process, job, &mut is) }, 0);
    is != 0
}

/// Not a test of its own: what the others do in a process apart.
#[test]
fn apart() {
    let Ok(part) = std::env::var(PART) else { return };
    let wait = || std::io::stdin().read_line(&mut String::new()).unwrap();
    match part.as_str() {
        // In the engine's place: tries to start a program before it is in the job and after.
        "engine" => {
            let start = || Command::new("cmd.exe").args(["/c", "exit"]).stdin(Stdio::null()).creation_flags(DETACHED_PROCESS).status().map_or_else(|e| e.raw_os_error().unwrap_or(-1), |_| 0);
            let before = start();
            println!("before {before}");
            wait();
            println!("after {}", start());
        }
        // In EyeCanSee's place: starts the one below, holds it, and is ended from outside.
        "eyecansee" => {
            let mut long = again("long");
            let job = hold("pdf engine", &long);
            assert!(job.is_some());
            println!("started {}", long.id());
            long.wait().unwrap();
        }
        // EyeCanSee in a job of others that lets none in: what becomes of its engine.
        "shut in" => {
            wait();
            let mut long = again("long");
            let job = hold("pdf engine", &long);
            println!("held {}", job.as_ref().map_or("in none", |j| if in_a_job(long.as_raw_handle(), j.handle.as_raw_handle()) { "in its own" } else { "in another" }));
            long.kill().unwrap();
            long.wait().unwrap();
            if let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE") {
                let e: &'static Engine = Box::leak(Box::new(Engine::new(WAIT, IDLE)));
                let pdf = std::env::temp_dir().join(format!("eyecansee-pdf-shut-in-{}.pdf", std::process::id()));
                std::fs::write(&pdf, super::tests::blank_pdf(3)).unwrap();
                println!("engine {:?}", e.count(&PathBuf::from(program), &pdf));
                std::fs::remove_file(&pdf).unwrap();
            }
            println!("end ");
        }
        // An engine busy for longer than the test lasts, which does not look at its input.
        "long" => std::thread::sleep(Duration::from_secs(120)),
        p => panic!("{p}"),
    }
}

/// The limits on the screen Windows says `job` has.
fn screen_of(job: &Job) -> u32 {
    let mut limits = JOBOBJECT_BASIC_UI_RESTRICTIONS::default();
    // SAFETY: the job is open; `limits` is what this class of information fills, with its size.
    let ok = unsafe { QueryInformationJobObject(job.handle.as_raw_handle(), JobObjectBasicUIRestrictions, (&raw mut limits).cast(), size_of_val(&limits) as u32, std::ptr::null_mut()) };
    assert_ne!(ok, 0);
    limits.UIRestrictionsClass
}

/// In the job the program starts no other, and has the limits on the screen when these tests are
/// in no job themselves (they may be: GitHub's, SSH's).
#[test]
fn the_engine_starts_no_other_program() {
    // SAFETY: a number that stands for this process, never closed.
    let nested = in_a_job(unsafe { GetCurrentProcess() }, std::ptr::null_mut());
    let mut child = again("engine");
    let mut out = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
    let mut number = |word: &str| out.by_ref().find_map(|l| l.split_once(&format!("{word} "))?.1.parse::<u32>().ok()).unwrap_or_else(|| panic!("no {word:?}"));
    assert_eq!(number("before"), 0, "no program started without the job either");
    let job = hold("pdf engine", &child).expect("a job");
    eprintln!("these tests in a job: {nested}; limits on the screen: {:#x}", job.screen);
    assert!(in_a_job(child.as_raw_handle(), job.handle.as_raw_handle()));
    assert!(job.screen == SCREEN || (nested && job.screen == JOB_OBJECT_UILIMIT_NONE), "{:#x}", job.screen);
    assert_eq!(screen_of(&job), job.screen);
    go(&mut child);
    let error = number("after");
    eprintln!("a program started in the job: error {error}");
    assert_ne!(error, 0, "a program started in the job");
    child.wait().unwrap();
}

/// EyeCanSee ended from outside (Task Manager), with the engine in the middle of something: the
/// engine ends with it.
#[test]
fn the_engine_ends_with_eyecansee() {
    let mut eyecansee = again("eyecansee");
    let pid: u32 = said(&mut eyecansee, "started").parse().unwrap();
    // SAFETY: a handle to wait for that process, ours alone once checked.
    let engine = unsafe {
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        assert!(!h.is_null(), "{}", std::io::Error::last_os_error());
        OwnedHandle::from_raw_handle(h)
    };
    // SAFETY: the handle is open.
    let ended = |ms| unsafe { WaitForSingleObject(engine.as_raw_handle(), ms) };
    assert_eq!(ended(500), WAIT_TIMEOUT, "ended by itself");
    eyecansee.kill().unwrap();
    eyecansee.wait().unwrap();
    assert_eq!(ended(10_000), WAIT_OBJECT_0, "still there without EyeCanSee");
}

/// A job no other goes inside, as one with limits on the screen (the least of them: no closing of the
/// session), and with as many programs as it likes.
fn closed_job() -> Job {
    let job = Job::new(JOB_OBJECT_UILIMIT_EXITWINDOWS).unwrap();
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the job is open; `limits` is what this class of information wants, with its size.
    assert_ne!(unsafe { SetInformationJobObject(job.handle.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) }, 0);
    job
}

/// `child` in a closed job; `None` when these tests are in a job themselves and Windows does not
/// let it in.
fn closed_in(child: &mut Child) -> Option<Job> {
    let job = closed_job();
    if let Err(e) = job.hold(child.as_raw_handle()) {
        eprintln!("not tried, these tests are in a job: {e}");
        child.kill().unwrap();
        return None;
    }
    Some(job)
}

/// The part "shut in", in a closed job: what it says.
fn shut_in() -> Option<String> {
    let mut child = again("shut in");
    let _job = closed_in(&mut child)?;
    go(&mut child);
    let mut said = String::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.contains("end ")) {
        said.push_str(&line);
        said.push('\n');
    }
    Some(said)
}

/// No job goes inside one with limits on the screen, as Windows' documentation says, or it does (the
/// Windows Server 2025 of GitHub, 12/12/2026): `hold` tells which, and what it gives holds the engine.
#[test]
fn inside_a_job_with_limits_a_job_of_its_own_or_none() {
    let Some(said) = shut_in() else { return };
    eprintln!("{said}");
    assert!(said.contains("held in none") || said.contains("held in its own"), "{said}");
}

/// The real engine where it can be put in no job: it works only if its own block on other programs
/// is there, and is the error of an engine without protection if not. Which of the two is said.
#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_in_no_job_live() {
    let Some(said) = shut_in() else { return };
    eprintln!("{said}");
    assert!(said.contains("engine Ok(3)") || said.contains(super::UNSAFE), "{said}");
}

/// EyeCanSee itself, as a program that forbids other jobs would start it, for long enough to look at
/// the screen: what the user sees of a PDF there. Its log says the rest.
#[test]
#[ignore = "opens EyeCanSee for 25 s: EYECANSEE_EXE=<its program>, EYECANSEE_TEST_PDF=<a PDF>, with its folders and EYECANSEE_LOG"]
fn eyecansee_in_no_job_live() {
    let var = |v: &str| std::env::var_os(v).unwrap_or_else(|| panic!("{v}"));
    let mut app = Command::new(var("EYECANSEE_EXE")).arg(var("EYECANSEE_TEST_PDF")).spawn().unwrap();
    let Some(job) = closed_in(&mut app) else { return };
    std::thread::sleep(Duration::from_secs(25));
    let ended = app.try_wait().unwrap();
    drop(job);
    app.wait().unwrap();
    assert!(ended.is_none(), "EyeCanSee ended by itself: {ended:?}");
}

/// The windows on the screen, with the names of their classes.
fn windows() -> Vec<(isize, String)> {
    unsafe extern "system" fn one(window: HWND, list: LPARAM) -> BOOL {
        let mut name = [0u16; 128];
        // SAFETY: called by `EnumWindows` below with a window and the list it was given.
        unsafe {
            if IsWindowVisible(window) != 0 {
                let n = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
                (*(list as *mut Vec<(isize, String)>)).push((window as isize, String::from_utf16_lossy(&name[..n.max(0) as usize])));
            }
        }
        1
    }
    let mut list = Vec::new();
    // SAFETY: `one` is called before it returns, with the list that lives here.
    unsafe { EnumWindows(Some(one), &raw mut list as LPARAM) };
    list
}

/// The real engine started with `flags`, in its job or not: what it answers, the programs Windows
/// started for it, and the windows that showed up in the first second.
fn started_with(flags: u32, in_job: bool, pdf: &std::path::Path) -> (String, String, Vec<String>) {
    let before = windows();
    let program = std::env::var_os("EYECANSEE_PDF_ENGINE").expect("EYECANSEE_PDF_ENGINE");
    let mut engine = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(flags).spawn().unwrap();
    // Kept until the engine has ended: closing its job ends it (KILL_ON_JOB_CLOSE).
    let job = in_job.then(|| hold("pdf engine", &engine));
    let mut seen = std::collections::BTreeSet::new();
    let end = std::time::Instant::now() + Duration::from_secs(1);
    while std::time::Instant::now() < end {
        seen.extend(windows().into_iter().filter(|w| !before.contains(w)).map(|w| w.1));
        std::thread::sleep(Duration::from_millis(2));
    }
    let path = pdf.to_str().unwrap();
    // It may have ended: then its answer is empty.
    let _ = write!(engine.stdin.as_mut().unwrap(), "pages {}\n{path}", path.len());
    let children = Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &format!("(Get-CimInstance Win32_Process -Filter 'ParentProcessId={}').Name -join ' '", engine.id())])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    drop(engine.stdin.take());
    let mut answer = String::new();
    std::io::Read::read_to_string(&mut engine.stdout.take().unwrap(), &mut answer).unwrap();
    engine.wait().unwrap();
    let held = job.map(|j| j.is_some());
    (format!("{:?} (job: {held:?})", answer.lines().collect::<Vec<_>>()), String::from_utf8_lossy(&children.stdout).trim().to_string(), seen.into_iter().collect())
}

/// Started as EyeCanSee starts it (DETACHED_PROCESS) the engine answers as before, has no conhost.exe
/// and shows no window, not even for a moment; what the flag of before did is told next to it. With
/// a console of its own it must show one: or this test would not see it.
#[test]
#[ignore = "looks at the screen, in the session: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_without_a_console_live() {
    let pdf = std::env::temp_dir().join(format!("eyecansee-pdf-console-{}.pdf", std::process::id()));
    std::fs::write(&pdf, super::tests::blank_pdf(3)).unwrap();
    for (name, flags) in [("DETACHED_PROCESS", DETACHED_PROCESS), ("CREATE_NO_WINDOW", CREATE_NO_WINDOW), ("CREATE_NEW_CONSOLE", CREATE_NEW_CONSOLE)] {
        for in_job in [false, true] {
            let (answer, children, windows) = started_with(flags, in_job, &pdf);
            eprintln!("console {name}: {answer}, its children {children:?}, new windows {windows:?}");
            match flags {
                DETACHED_PROCESS => assert!(answer.contains("\"pages 3\"") && children.is_empty() && windows.is_empty()),
                CREATE_NEW_CONSOLE if !in_job => assert!(!windows.is_empty(), "a console is not seen: the test says nothing"),
                _ => {}
            }
        }
    }
    std::fs::remove_file(&pdf).unwrap();
}

/// The real engine: held from its start, and it counts and draws in there. What its own block on
/// other programs says is told (`starts_no_programs`), as it is not promised by Windows.
#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_held_live() {
    let program = PathBuf::from(std::env::var_os("EYECANSEE_PDF_ENGINE").expect("EYECANSEE_PDF_ENGINE"));
    let e: &'static Engine = Box::leak(Box::new(Engine::new(WAIT, IDLE)));
    let pdf = std::env::temp_dir().join(format!("eyecansee-pdf-held-{}.pdf", std::process::id()));
    std::fs::write(&pdf, super::tests::blank_pdf(3)).unwrap();
    assert_eq!(e.count(&program, &pdf), Ok(3));
    assert_eq!(e.draw(&program, &pdf, 2, 300).unwrap().dimensions(), (212, 300));
    std::fs::remove_file(&pdf).unwrap();
    let running = e.running.lock().unwrap();
    let r = running.as_ref().expect("running");
    let job = r.job.as_ref().expect("a job");
    assert!(in_a_job(r.child.as_raw_handle(), job.handle.as_raw_handle()));
    eprintln!("engine held: limits on the screen {:#x}; its own block on other programs: {}", job.screen, job::starts_no_programs(&r.child));
}
