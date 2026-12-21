//! The engine's side in EyeCanSee, with a pretend engine (`fake`): a shell script that runs the
//! "model" it is given, so each test writes what the engine says. On Linux, where the engine is
//! held in with `pre_exec`; Windows has its round of #175 in winvm. And, `#[ignore]`, the cost of
//! the real engine for each file.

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
    for _ in 0..100 {
        match Command::new(&program).args(["0", "/dev/null"]).status() {
            Ok(_) => break,
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("{e}"),
        }
    }
    program
}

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
    assert_eq!(said_by("good", &format!("{HELLO_SH}{TRIANGLE}"), Duration::from_secs(20)), Ok(triangle()));
}

/// The kind first, then the path (`tools/occt/`, the engine's `main`).
#[test]
fn kind_and_path_given() {
    let dir = Scratch::new("eyecansee-occt-engine-args");
    let model = dir.join("model.iges");
    std::fs::write(&model, format!("{HELLO_SH}echo \"error kind $1 path $2\"\n")).unwrap();
    let e = read(&fake(&dir), &model, 1, Use::Viewer, Duration::from_secs(20)).unwrap_err();
    assert_eq!(e, format!("kind 1 path {}", model.display()));
}

/// The engine's own words, said as they are (the texts of the library of 0.79.0).
#[test]
fn the_engines_error() {
    let e = said_by("error", &format!("{HELLO_SH}echo 'error no surfaces in the file'\nexit 1\n"), Duration::from_secs(20));
    assert_eq!(e, Err("no surfaces in the file".to_string()));
}

/// Whether the process `pid` is gone, waited for: not even a zombie left.
fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

/// A model that takes longer than its time: the engine is stopped and waited for, and the error
/// says so, within the time and not when the engine would have ended.
#[test]
fn stopped_after_its_time() {
    let dir = Scratch::new("eyecansee-occt-engine-slow");
    let model = dir.join("model.step");
    std::fs::write(&model, format!("{HELLO_SH}echo $$ > \"$2.pid\"\nexec sleep 30\n")).unwrap();
    let t = Instant::now();
    let e = read(&fake(&dir), &model, 0, Use::Viewer, Duration::from_millis(500));
    let took = t.elapsed();
    let pid: u32 = std::fs::read_to_string(dir.join("model.step.pid")).unwrap().trim().parse().unwrap();
    assert_eq!(e, Err(timeout(Duration::from_millis(500))));
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(gone(pid), "the engine {pid} is still there");
}

/// An answer cut short, or a line without its end, is an engine that answered wrong, not a model.
#[test]
fn answer_cut_short() {
    let e = said_by("cut", &format!("{HELLO_SH}printf 'ok 3 1 0\\n'\nprintf '\\000\\000\\000\\000'\n"), Duration::from_secs(20)).unwrap_err();
    assert!(e.contains("cut short: 4 bytes of 36"), "{e}");
    let e = said_by("line", &format!("{HELLO_SH}head -c 10000 /dev/zero | tr '\\0' a\n"), Duration::from_secs(20)).unwrap_err();
    assert!(e.contains("a line cut short"), "{e}");
    let e = said_by("words", &format!("{HELLO_SH}echo 'ok 3 1'\n"), Duration::from_secs(20)).unwrap_err();
    assert!(e.contains("bad answer \"ok 3 1\""), "{e}");
}

/// Counts past the caps are refused before a byte is read, as the cap of the triangles says
/// (`model_limit::OTHER`): no memory asked for them, no wait for bytes that never come.
#[test]
fn counts_past_the_caps() {
    let t = Instant::now();
    let e = said_by("huge", &format!("{HELLO_SH}echo 'ok 4000000000 4000000000 1'\nexec sleep 30\n"), Duration::from_secs(20));
    assert_eq!(e, Err(OTHER.error()));
    let e = said_by("points", &format!("{HELLO_SH}echo 'ok 99999999999 1 0'\nexec sleep 30\n"), Duration::from_secs(20));
    assert_eq!(e, Err(too_many(OFFERED, OTHER.offered())));
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
}

/// Not our engine, or one that ends without an answer.
#[test]
fn no_answer() {
    let e = said_by("hello", "echo 'eyecansee-occt-engine 2'\n", Duration::from_secs(20)).unwrap_err();
    assert!(e.contains("not the CAD engine this EyeCanSee knows"), "{e}");
    let e = said_by("ended", &format!("{HELLO_SH}exit 0\n"), Duration::from_secs(20)).unwrap_err();
    assert_eq!(e, "the CAD engine gave no answer: it ended");
    let dir = Scratch::new("eyecansee-occt-engine-absent");
    let e = read(&dir.join(PROGRAM), &dir.join("model.step"), 0, Use::Viewer, Duration::from_secs(20)).unwrap_err();
    assert!(e.starts_with("the CAD engine did not start"), "{e}");
}

/// Out of memory, as the engine says it or as the system ends it (Piero, 21/12: its own message).
#[test]
fn out_of_memory() {
    let e = said_by("memory", &format!("{HELLO_SH}echo 'error out of memory'\nexit 1\n"), Duration::from_secs(20));
    assert_eq!(e, Err(memory()));
    let e = said_by("signal", &format!("{HELLO_SH}kill -s SEGV $$\n"), Duration::from_secs(20));
    assert_eq!(e, Err(memory()));
}

/// The engine may take at most 4 GB (Piero, 21/12), as the shell counts it (KB).
#[test]
fn memory_capped() {
    let e = said_by("cap", &format!("{HELLO_SH}echo \"error $(ulimit -v)\"\n"), Duration::from_secs(20)).unwrap_err();
    assert_eq!(e, (MEMORY_CAP / 1024).to_string());
}

/// No core dump when the engine crashes, as memory that runs out often ends: none of hundreds of
/// MB left on the disk each time (#175). The shell counts it in blocks: 0, none.
#[test]
fn no_core_dump() {
    let e = said_by("core", &format!("{HELLO_SH}echo \"error $(ulimit -c) $(ulimit -H -c)\"\n"), Duration::from_secs(20)).unwrap_err();
    assert_eq!(e, "0 0");
}

/// The times decided by Piero on 21/12, and one lane for the thumbnails and the conversion of a
/// folder: one engine at a time there.
#[test]
fn times_and_lanes() {
    assert_eq!([Use::Viewer, Use::Thumbnail, Use::Batch].map(|u| u.wait().as_secs()), [60, 15, 60]);
    assert!(std::ptr::eq(Use::Thumbnail.lane(), Use::Batch.lane()));
    assert!(!std::ptr::eq(Use::Viewer.lane(), Use::Batch.lane()));
}

/// The new messages, in the viewer, in the lists and on the thumbnail.
#[test]
fn said_to_the_user() {
    use crate::i18n::I18n;
    let (en, it) = (I18n::new("en"), I18n::new("it"));
    let late = timeout(Use::Viewer.wait());
    assert_eq!(en.load_error(&late), "The CAD engine took too long on this model and was stopped (after 60 seconds).");
    assert_eq!(it.load_error(&late), "Il motore CAD ci ha messo troppo con questo modello ed è stato fermato (dopo 60 secondi).");
    assert_eq!(en.brief_load(&late).as_deref(), Some("took too long to read"));
    assert_eq!(it.brief_load(&late).as_deref(), Some("lettura troppo lunga"));
    assert_eq!(en.load_error(&memory()), "The model needs more memory than the CAD engine may use.");
    assert_eq!(it.load_error(&memory()), "Il modello richiede più memoria di quella che il motore CAD può usare.");
    assert_eq!(en.brief_load(&memory()).as_deref(), Some("needs too much memory"));
    assert_eq!(it.brief_load(&memory()).as_deref(), Some("richiede troppa memoria"));
    assert_eq!(en.cannot_load("a.step", &late), "Cannot open a.step\nThe CAD engine took too long on this model and was stopped (after 60 seconds).");
    let (id, detail) = late.split_once('\u{1}').unwrap();
    assert_eq!(en.error_md(id, detail), crate::save_dialogs::md(&en.load_error(&late)));
    for e in [late.as_str(), &memory()] {
        assert_eq!(crate::grid::too_large_sign(e), Some(crate::icons::Icon::Model), "{e}");
    }
}

/// The cost of the engine as a program for each file: its start (an empty file, which it refuses
/// at once), then each STEP, IGES and BREP of `EYECANSEE_STEP` read whole, with the bytes of its
/// model. With the engine in `EYECANSEE_OCCT`.
#[test]
#[ignore = "needs the CAD engine and models: EYECANSEE_OCCT, EYECANSEE_STEP"]
fn occt_engine_cost_live() {
    let (Ok(program), Ok(models)) = (std::env::var("EYECANSEE_OCCT"), std::env::var("EYECANSEE_STEP")) else { return };
    let (program, dir) = (PathBuf::from(program), Scratch::new("eyecansee-occt-engine-cost"));
    let empty = dir.join("empty.step");
    std::fs::write(&empty, b"").unwrap();
    let mut starts: Vec<Duration> = (0..10)
        .map(|_| {
            let t = Instant::now();
            let _ = read(&program, &empty, 0, Use::Viewer, Use::Viewer.wait());
            t.elapsed()
        })
        .collect();
    starts.sort();
    println!("start and refusal of an empty file: median {:.1?}, fastest {:.1?}", starts[5], starts[0]);
    for f in std::fs::read_dir(&models).unwrap().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        if !crate::occt::occt_name(&name) {
            continue;
        }
        let t = Instant::now();
        match read(&program, &f.path(), crate::occt::kind_of(&std::fs::read(f.path()).unwrap(), &name), Use::Viewer, Use::Viewer.wait()) {
            Ok(raw) => {
                let bytes = raw.pos.len() * 12 + raw.tris.len() * 12 + raw.colors.as_ref().map_or(0, |c| c.len() * 3);
                println!("{name}: {} triangles, {bytes} bytes from the engine, {:.1?}", raw.tris.len(), t.elapsed());
            }
            Err(e) => println!("{name}: ERROR {e} after {:.1?}", t.elapsed()),
        }
    }
}

/// The real engine under memory caps far lower than ours, on a model of some tens of MB
/// (`nist_ftc_09_asme1_ap242-e1.stp` of test-files): it ends within seconds, with its model,
/// its error or a crash, and is never stopped by its time. Its first build (21/12) stayed
/// waiting forever: Open CASCADE could not start a thread of its pool, did not see it, and
/// waited for it (#175). The cap is lowered by a script that starts the engine. With the engine
/// in `EYECANSEE_OCCT` and the model in `EYECANSEE_STEP_FILE`.
#[test]
#[ignore = "needs the CAD engine and a model: EYECANSEE_OCCT, EYECANSEE_STEP_FILE"]
fn occt_engine_low_cap_live() {
    use std::os::unix::fs::PermissionsExt;
    let (Ok(engine), Ok(model)) = (std::env::var("EYECANSEE_OCCT"), std::env::var("EYECANSEE_STEP_FILE")) else { return };
    let dir = Scratch::new("eyecansee-occt-engine-low-cap");
    let name = Path::new(&model).file_name().unwrap().to_string_lossy().to_string();
    let kind = crate::occt::kind_of(&std::fs::read(&model).unwrap(), &name);
    let wait = Duration::from_secs(30);
    for kb in [120 * 1024, 200 * 1024, 400 * 1024] {
        let program = dir.join(format!("engine-{kb}"));
        std::fs::write(&program, format!("#!/bin/sh\nulimit -v {kb}\nexec '{engine}' \"$@\"\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let t = Instant::now();
        let read = read(&program, Path::new(&model), kind, Use::Viewer, wait).map(|raw| raw.tris.len());
        println!("{} MB: {read:?} after {:.1?}", kb / 1024, t.elapsed());
        assert_ne!(read, Err(timeout(wait)), "{} MB: waited until its time", kb / 1024);
        assert!(t.elapsed() < Duration::from_secs(20), "{} MB: {:?}", kb / 1024, t.elapsed());
    }
}
