//! The engine's side in EyeCanSee, with a pretend engine (`fake`): a shell script that runs the
//! "model" it is given, so each test writes what the engine says. On Linux, where the engine is
//! held in with `pre_exec`; Windows has its own (`win_tests`). The real engine: `live_tests`.

#![cfg(target_os = "linux")]

use super::*;
use crate::test_folders::Scratch;
use std::path::PathBuf;

/// The pretend engine in `dir`: it runs its second argument, the model, as a shell script.
fn fake(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join(PROGRAM);
    std::fs::write(&program, "#!/bin/sh\n. \"$2\"\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    // A program just written can be "busy" (ETXTBSY) for a moment while another test's thread
    // starts a program: wait until it runs.
    let wait = crate::test_wait::Wait::within(60);
    loop {
        wait.check(|| format!("{} not busy any more", program.display()));
        match Command::new(&program).args(["0", "/dev/null"]).status() {
            Ok(_) => break,
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("{e}"),
        }
    }
    program
}

/// The time of a model that is read or refused before it ends: a safety net, for a busy computer.
const LONG: Duration = Duration::from_secs(60);

/// The engine's hello, as the pretend engine's script says it.
const HELLO_SH: &str = "echo 'eyecansee-occt-engine 1'\n";

/// What the pretend engine says for a model whose script is `script`, within `wait`.
fn said_by(name: &str, script: &str, wait: Duration) -> Result<Raw, String> {
    let dir = Scratch::new(&format!("eyecansee-occt-engine-{name}"));
    let model = dir.join("model.step");
    std::fs::write(&model, script).unwrap();
    read(&fake(&dir), &model, 0, Use::Viewer, wait)
}

/// A triangle (0,0,0) (1,0,0) (0,1,0), red, as the engine writes it: little-endian bytes in
/// `printf`'s octal escapes.
const TRIANGLE: &str = "printf 'ok 3 1 1\\n'\n\
    printf '\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000'\n\
    printf '\\000\\000\\200\\077\\000\\000\\000\\000\\000\\000\\000\\000'\n\
    printf '\\000\\000\\000\\000\\000\\000\\200\\077\\000\\000\\000\\000'\n\
    printf '\\000\\000\\000\\000\\001\\000\\000\\000\\002\\000\\000\\000'\n\
    printf '\\377\\000\\000'\n";

fn triangle() -> Raw {
    Raw { pos: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], tris: vec![[0, 1, 2]], colors: Some(vec![[255, 0, 0]]) }
}

#[test]
fn a_model_comes_back() {
    assert_eq!(said_by("good", &format!("{HELLO_SH}{TRIANGLE}"), LONG), Ok(triangle()));
}

/// The kind first, then the path (`tools/occt/`, the engine's `main`).
#[test]
fn kind_and_path_given() {
    let dir = Scratch::new("eyecansee-occt-engine-args");
    let model = dir.join("model.iges");
    let seen = dir.join("seen");
    std::fs::write(&model, format!("{HELLO_SH}echo \"kind $1 path $2\" > '{}'\n", seen.display())).unwrap();
    let _ = read(&fake(&dir), &model, 1, Use::Viewer, LONG);
    assert_eq!(std::fs::read_to_string(seen).unwrap(), format!("kind 1 path {}\n", model.display()));
}

/// The engine's own words do not come through: only why, as one of ours (`engine_error`).
#[test]
fn the_engines_error() {
    let e = said_by("error", &format!("{HELLO_SH}echo 'error no surfaces in the file'\nexit 1\n"), LONG);
    assert_eq!(e, Err(no_surfaces()));
}

/// Whether the process `pid` is gone, waited for: not even a zombie left.
fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

/// A model that takes longer than its time: the engine is stopped and waited for, and the error
/// says so, not when the engine would have ended. Its time begins once it works (`WORKING`).
#[test]
fn stopped_after_its_time() {
    let dir = Scratch::new("eyecansee-occt-engine-slow");
    let model = dir.join("model.step");
    std::fs::write(&model, format!("{HELLO_SH}echo $$ > \"$2.pid\"\nexec sleep 600\n")).unwrap();
    let said = dir.join("model.step.pid");
    let pid_said = said.clone();
    WORKING.set(Some(Box::new(move || std::fs::read_to_string(&pid_said).is_ok_and(|s| s.ends_with('\n')))));
    let t = Instant::now();
    let e = read(&fake(&dir), &model, 0, Use::Viewer, Duration::from_millis(500));
    let took = t.elapsed();
    WORKING.set(None);
    let pid: u32 = std::fs::read_to_string(said).unwrap().trim().parse().unwrap();
    assert_eq!(e, Err(timeout(Duration::from_millis(500))));
    assert!(took < Duration::from_secs(600), "{took:?}");
    assert!(gone(pid), "the engine {pid} is still there");
}

/// CADX: a model no longer wanted does not wait for the lane another holds (an export of two minutes), and
/// starts no engine; read on the same thread after it, one is read as always.
#[test]
fn one_no_longer_wanted_leaves_the_lane() {
    let dir = Scratch::new("eyecansee-occt-engine-unwanted");
    let model = dir.join("model.step");
    std::fs::write(&model, format!("{HELLO_SH}{TRIANGLE}")).unwrap();
    let program = fake(&dir);
    let read = || read(&program, &model, 0, Use::Viewer, LONG);
    let held = Use::Viewer.lane().lock().unwrap_or_else(PoisonError::into_inner);
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let times = asked.clone();
    let stop = move || times.replace(times.get() + 1) == 2;
    assert_eq!(stopping_when(stop, read), Err(STOPPED.to_string()));
    assert_eq!(asked.get(), 3);
    drop(held);
    assert_eq!(read(), Ok(triangle()));
    assert_eq!(stopping_when(|| false, read), Ok(triangle()));
}

/// An answer cut short, or a line without its end, is an engine that answered wrong, not a model:
/// said as a file that cannot be read, why in the log only.
#[test]
fn answer_cut_short() {
    for (name, script) in [
        ("cut", "printf 'ok 3 1 0\\n'\nprintf '\\000\\000\\000\\000'\n"),
        ("line", "head -c 10000 /dev/zero | tr '\\0' a\n"),
        ("words", "echo 'ok 3 1'\n"),
    ] {
        assert_eq!(said_by(name, &format!("{HELLO_SH}{script}"), LONG), Err(unreadable()), "{name}");
    }
}

/// Counts past the caps are refused before a byte is read, as the cap of the triangles says
/// (`model_limit::OTHER`): no memory asked for them, no wait for bytes that never come, and the
/// engine that would send them is stopped.
#[test]
fn counts_past_the_caps() {
    let t = Instant::now();
    for (name, counts, error) in [("huge", "4000000000 4000000000 1", OTHER.error()), ("points", "99999999999 1 0", too_many(OFFERED, OTHER.offered()))] {
        let dir = Scratch::new(&format!("eyecansee-occt-engine-{name}"));
        let model = dir.join("model.step");
        std::fs::write(&model, format!("{HELLO_SH}echo $$ > \"$2.pid\"\necho 'ok {counts}'\nexec sleep 600\n")).unwrap();
        assert_eq!(read(&fake(&dir), &model, 0, Use::Viewer, LONG), Err(error), "{name}");
        let pid: u32 = std::fs::read_to_string(dir.join("model.step.pid")).unwrap().trim().parse().unwrap();
        assert!(gone(pid), "{name}: the engine {pid} is still there");
    }
    assert!(t.elapsed() < Duration::from_secs(600), "{:?}", t.elapsed());
}

/// Not our engine, or one that does not start, is not the file's fault; one that ends without an
/// answer about the model is.
#[test]
fn no_answer() {
    assert_eq!(said_by("hello", "echo 'eyecansee-occt-engine 2'\n", LONG), Err(not_started("")));
    assert_eq!(said_by("silent", "exit 0\n", LONG), Err(not_started("")));
    assert_eq!(said_by("ended", &format!("{HELLO_SH}exit 0\n"), LONG), Err(unreadable()));
    let dir = Scratch::new("eyecansee-occt-engine-absent");
    assert_eq!(read(&dir.join(PROGRAM), &dir.join("model.step"), 0, Use::Viewer, LONG), Err(not_started("")));
    // Not for good: no more processes, or no memory, now.
    let now = [libc::EAGAIN, libc::ENOMEM, libc::ENOEXEC, libc::ENOENT, libc::EACCES];
    assert_eq!(now.map(|code| for_good(&std::io::Error::from_raw_os_error(code))), [false, false, true, true, true]);
}

/// Out of memory, as the engine says it or as the system ends it (Piero, 21/12: its own message).
#[test]
fn out_of_memory() {
    let e = said_by("memory", &format!("{HELLO_SH}echo 'error out of memory'\nexit 1\n"), LONG);
    assert_eq!(e, Err(memory()));
    let e = said_by("signal", &format!("{HELLO_SH}kill -s SEGV $$\n"), LONG);
    assert_eq!(e, Err(memory()));
}

/// What the shell commands `ask` print in the engine's place.
fn limits(name: &str, ask: &str) -> String {
    let dir = Scratch::new(&format!("eyecansee-occt-engine-{name}-limits"));
    let seen = dir.join("seen");
    let _ = said_by(name, &format!("{HELLO_SH}{{ {ask}; }} > '{}'\n", seen.display()), LONG);
    std::fs::read_to_string(seen).unwrap()
}

/// The engine may take at most 4 GB (Piero, 21/12), as the shell counts it (KB).
#[test]
fn memory_capped() {
    assert_eq!(limits("cap", "ulimit -v"), format!("{}\n", MEMORY_CAP / 1024));
}

/// No core dump when the engine crashes, as memory that runs out often ends: none of hundreds of
/// MB left on the disk each time (#175). The shell counts it in blocks: 0, none.
#[test]
fn no_core_dump() {
    assert_eq!(limits("core", "ulimit -c; ulimit -H -c"), "0\n0\n");
}

/// The times decided by Piero on 21/12 and 22/12, and one lane for the thumbnails and the conversion of a
/// folder: one engine at a time there.
#[test]
fn times_and_lanes() {
    assert_eq!([Use::Viewer, Use::Thumbnail, Use::Batch].map(|u| u.wait().as_secs()), [120, 15, 120]);
    assert!(std::ptr::eq(Use::Thumbnail.lane(), Use::Batch.lane()));
    assert!(!std::ptr::eq(Use::Viewer.lane(), Use::Batch.lane()));
}
