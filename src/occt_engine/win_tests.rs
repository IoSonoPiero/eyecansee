//! The engine's side in EyeCanSee on Windows: the job object it is held in (`win_job`), with a
//! pretend engine, a batch file that runs the "model" it is given (cmd.exe alone, no other program:
//! the job lets one in), or with this test program started again on the one test `apart`.
//! `#[ignore]`, the real engine when EyeCanSee is ended.

use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

use windows_sys::Win32::System::JobObjects::{
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, QueryInformationJobObject,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};

use super::*;
use crate::test_folders::Scratch;
use crate::win_job::{closed, hold};

const LONG: Duration = Duration::from_secs(60);
/// Which part `apart` does, and with what; without the first, nothing.
const PART: &str = "EYECANSEE_TEST_CAD_PART";
const WITH: &str = "EYECANSEE_TEST_CAD_WITH";
/// The model that never ends: it keeps the file `lock`, next to it, open for as long as it runs.
const ENDLESS: &str = "(for /l %%i in (1,0,2) do @set I=%%i) > \"%~dp0lock\"";

/// The pretend engine in `dir`, and its model: the engine waits to be told to go on, says what is in
/// `answer` as it is, then runs `then`.
fn fake(dir: &Path, answer: &[u8], then: &str) -> (PathBuf, PathBuf) {
    let (program, model) = (dir.join("engine.cmd"), dir.join("model.cmd"));
    std::fs::write(&program, "@echo off\r\nset GO=\r\nset /p GO=\r\nif not \"%GO%\"==\"go\" exit 9\r\ncall \"%~2\"\r\n").unwrap();
    std::fs::write(dir.join("answer"), answer).unwrap();
    std::fs::write(&model, format!("@type \"%~dp0answer\"\r\n{then}\r\n")).unwrap();
    (program, model)
}

fn said_by(name: &str, answer: &[u8], then: &str, wait: Duration) -> Result<Raw, String> {
    let dir = Scratch::new(&format!("eyecansee-occt-engine-win-{name}"));
    let (program, model) = fake(&dir, answer, then);
    read(&program, &model, 0, Use::Viewer, wait)
}

/// A triangle (0,0,0) (1,0,0) (0,1,0), red, as the engine says it.
fn triangle() -> (Vec<u8>, Raw) {
    let raw = Raw { pos: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], tris: vec![[0, 1, 2]], colors: Some(vec![[255, 0, 0]]) };
    let mut said = b"eyecansee-occt-engine 1\nok 3 1 1\n".to_vec();
    said.extend(raw.pos.iter().flatten().flat_map(|f| f.to_le_bytes()));
    said.extend(raw.tris.iter().flatten().flat_map(|i| i.to_le_bytes()));
    said.extend([255, 0, 0]);
    (said, raw)
}

/// Told to go on once it is in its job, the engine answers: a model, or its error.
#[test]
fn an_answer_comes_back() {
    let (said, raw) = triangle();
    assert_eq!(said_by("good", &said, "", LONG), Ok(raw));
    let e = said_by("error", b"eyecansee-occt-engine 1\nerror no surfaces in the file\n", "exit 1", LONG);
    assert_eq!(e, Err(no_surfaces()));
}

/// Out of memory as the engine says it. A crash with little memory is a file Open CASCADE cannot
/// take (seen on Windows 11 on 21/12), and one that ends by itself without an answer did not crash.
#[test]
fn out_of_memory() {
    let hello = b"eyecansee-occt-engine 1\n";
    assert_eq!(said_by("memory", b"eyecansee-occt-engine 1\nerror out of memory\n", "exit 1", LONG), Err(memory()));
    for code in ["-1073741819", "2"] {
        assert_eq!(said_by("crash", hello, &format!("exit {code}"), LONG), Err(unreadable()), "{code}");
    }
}

/// Not our engine, one that ends before its hello, and one that does not start: not the file's fault.
#[test]
fn an_engine_that_does_not_work() {
    assert_eq!(said_by("other", b"eyecansee-occt-engine 2\n", "", LONG), Err(not_working("")));
    assert_eq!(said_by("silent", b"", "exit 1", LONG), Err(not_working("")));
    let dir = Scratch::new("eyecansee-occt-engine-win-absent");
    assert_eq!(read(&dir.join("engine.exe"), &dir.join("model.step"), 0, Use::Viewer, LONG), Err(not_working("")));
}

/// A crash is memory that ran out only for an engine that had had half of what it may.
#[test]
fn crash_near_the_cap() {
    use std::os::windows::process::ExitStatusExt;
    let memory = |code, peak| crash_of_memory(ExitStatus::from_raw(code), peak, 100);
    for code in [0xC000_0005, 0xC000_00FD, 3] {
        assert_eq!([Some(100), Some(50), Some(49), Some(0), None].map(|peak| memory(code, peak)), [true, true, false, false, false], "{code:#x}");
    }
    assert_eq!([0, 1, 2].map(|code| memory(code, Some(100))), [false; 3]);
}

/// Whether the engine of `ENDLESS` is running: Windows does not delete a file somebody has open.
fn running(dir: &Path) -> bool {
    let lock = dir.join("lock");
    lock.exists() && std::fs::remove_file(&lock).is_err()
}

/// Waits until `what`, for `test_wait`'s limit of 60 seconds at most.
fn until(what: impl Fn() -> bool) -> bool {
    let wait = crate::test_wait::Wait::within(60);
    while !what() {
        if wait.over() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// A model that takes longer than its time: the engine is stopped, and the error says so. Its time
/// begins once it works (`WORKING`): it is seen running before.
#[test]
fn stopped_after_its_time() {
    let dir = Scratch::new("eyecansee-occt-engine-win-slow");
    let (program, model) = fake(&dir, b"eyecansee-occt-engine 1\n", ENDLESS);
    let wait = Duration::from_millis(500);
    let folder = dir.to_path_buf();
    WORKING.set(Some(Box::new(move || running(&folder))));
    // The model never ends by itself: this comes back only if the engine is stopped.
    let e = read(&program, &model, 0, Use::Viewer, wait);
    WORKING.set(None);
    assert_eq!(e, Err(timeout(wait)));
    assert!(!running(&dir), "the engine is still there");
}

/// This program again, on `part`.
fn again(part: &str, with: &Path) -> Child {
    let name = format!("{}::apart", module_path!().split_once("::").unwrap().1);
    Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .envs([(PART, part.as_ref()), (WITH, with.as_os_str())])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .unwrap()
}

/// `child` told to go on, and all it says until it ends.
fn go(mut child: Child) -> String {
    writeln!(child.stdin.as_mut().unwrap(), "go").unwrap();
    String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned()
}

/// Not a test of its own: what the others do in a process apart.
#[test]
fn apart() {
    let (Ok(part), Some(with)) = (std::env::var(PART), std::env::var_os(WITH).map(PathBuf::from)) else { return };
    let wait = || std::io::stdin().read_line(&mut String::new()).unwrap();
    match part.as_str() {
        // In the engine's place: asks for memory once it is held.
        "memory" => {
            wait();
            let given = |mb: usize| Vec::<u8>::new().try_reserve_exact(mb << 20).is_ok();
            println!("[50 MB {}, 400 MB {}]", given(50), given(400));
        }
        // In EyeCanSee's place: reads the model `with` (the pretend engine's, or a real one).
        "eyecansee" => {
            wait();
            let (program, kind) = match std::env::var_os("EYECANSEE_OCCT") {
                Some(engine) if with.extension().is_none_or(|e| e != "cmd") => (PathBuf::from(engine), crate::occt::kind_of(&std::fs::read(&with).unwrap(), &with.to_string_lossy())),
                _ => (with.with_file_name("engine.cmd"), 0),
            };
            println!("[{:?}]", read(&program, &with, kind, Use::Viewer, Duration::from_secs(120)).map(|raw| raw.tris.len()));
        }
        p => panic!("{p}"),
    }
}

/// The job holds the engine to its memory, to one process, and to our own life.
#[test]
fn held_to_its_memory() {
    let child = again("memory", Path::new(""));
    let job = hold("occt engine", &child, Some(200 << 20)).expect("a job");
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // SAFETY: the job is open; `limits` is what this class of information fills, with its size.
    let ok = unsafe { QueryInformationJobObject(job.handle.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw mut limits).cast(), size_of_val(&limits) as u32, std::ptr::null_mut()) };
    assert_ne!(ok, 0);
    let all = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    assert_eq!((limits.BasicLimitInformation.LimitFlags, limits.ProcessMemoryLimit), (all, 200 << 20));
    let said = go(child);
    assert!(said.contains("[50 MB true, 400 MB false]"), "{said}");
    let peak = job.peak_memory().unwrap();
    assert!((50 << 20..=200 << 20).contains(&peak), "{peak}");
}

/// EyeCanSee ended from outside (Task Manager) while the engine works: the engine ends with it.
#[test]
fn the_engine_ends_with_eyecansee() {
    let dir = Scratch::new("eyecansee-occt-engine-win-killed");
    let (_, model) = fake(&dir, b"eyecansee-occt-engine 1\n", ENDLESS);
    let mut eyecansee = again("eyecansee", &model);
    writeln!(eyecansee.stdin.as_mut().unwrap(), "go").unwrap();
    assert!(until(|| running(&dir)), "it never started");
    std::thread::sleep(Duration::from_millis(500));
    assert!(running(&dir), "ended by itself");
    eyecansee.kill().unwrap();
    eyecansee.wait().unwrap();
    assert!(until(|| !running(&dir)), "still there without EyeCanSee");
}

/// EyeCanSee in a job of others that may let no other in (`win_job`): the model opens all the same.
#[test]
fn a_model_opens_without_a_job() {
    let dir = Scratch::new("eyecansee-occt-engine-win-shut-in");
    let (_, model) = fake(&dir, &triangle().0, "");
    let mut eyecansee = again("eyecansee", &model);
    let job = closed();
    if let Err(e) = job.hold(eyecansee.as_raw_handle()) {
        eprintln!("not tried, these tests are in a job: {e}");
        eyecansee.kill().unwrap();
        eyecansee.wait().unwrap();
        return;
    }
    let said = go(eyecansee);
    assert!(said.contains("[Ok(1)]"), "{said}");
}

/// The programs `parent` started that are still there, as Windows lists them.
fn children(parent: u32) -> Vec<String> {
    let list = format!("Get-CimInstance Win32_Process -Filter 'ParentProcessId={parent}' | ForEach-Object {{ $_.Name }}");
    let out = Command::new("powershell.exe").args(["-NoProfile", "-Command", &list]).creation_flags(CREATE_NO_WINDOW).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect()
}

/// The real engine in the middle of a model that takes it some seconds, and EyeCanSee ended from
/// outside: the engine, its only program (no console's), ends too.
#[test]
#[ignore = "needs the CAD engine and a large model: EYECANSEE_OCCT, EYECANSEE_STEP_BIG"]
fn occt_engine_ends_with_eyecansee_live() {
    let model = PathBuf::from(std::env::var_os("EYECANSEE_STEP_BIG").expect("EYECANSEE_STEP_BIG"));
    let mut eyecansee = again("eyecansee", &model);
    let pid = eyecansee.id();
    writeln!(eyecansee.stdin.as_mut().unwrap(), "go").unwrap();
    assert!(until(|| !children(pid).is_empty()), "it never started");
    std::thread::sleep(Duration::from_secs(2));
    let working = children(pid);
    println!("while it works: {working:?}");
    assert_eq!(working, [PROGRAM]);
    eyecansee.kill().unwrap();
    eyecansee.wait().unwrap();
    assert!(until(|| children(pid).is_empty()), "still there without EyeCanSee: {:?}", children(pid));
}

/// The real engine on a model that takes it longer than its time: stopped within it, the error says
/// so, and no engine is left.
#[test]
#[ignore = "needs the CAD engine and a large model: EYECANSEE_OCCT, EYECANSEE_STEP_BIG"]
fn occt_engine_stopped_live() {
    let var = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_else(|| panic!("{v}")));
    let (engine, model, wait) = (var("EYECANSEE_OCCT"), var("EYECANSEE_STEP_BIG"), Duration::from_secs(4));
    let kind = crate::occt::kind_of(&std::fs::read(&model).unwrap(), &model.to_string_lossy());
    let t = Instant::now();
    let e = read(&engine, &model, kind, Use::Thumbnail, wait);
    println!("{:?} after {:.1?}", e.as_ref().map(|raw| raw.tris.len()), t.elapsed());
    assert_eq!(e.err(), Some(timeout(wait)));
    assert!(t.elapsed() < wait + Duration::from_secs(2), "{:?}", t.elapsed());
    let left = children(std::process::id());
    assert!(!left.iter().any(|p| p == PROGRAM), "{left:?}");
}
