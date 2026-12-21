//! The real CAD engine (`#[ignore]`), on Linux and on Windows.

use super::*;
use crate::test_folders::Scratch;
use std::path::PathBuf;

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
/// waited for it (#175). With the engine in `EYECANSEE_OCCT` and the model in
/// `EYECANSEE_STEP_FILE`.
#[test]
#[ignore = "needs the CAD engine and a model: EYECANSEE_OCCT, EYECANSEE_STEP_FILE"]
fn occt_engine_low_cap_live() {
    let (Ok(engine), Ok(model)) = (std::env::var("EYECANSEE_OCCT"), std::env::var("EYECANSEE_STEP_FILE")) else { return };
    let name = Path::new(&model).file_name().unwrap().to_string_lossy().to_string();
    let kind = crate::occt::kind_of(&std::fs::read(&model).unwrap(), &name);
    let wait = Duration::from_secs(30);
    // Windows counts the memory the engine has, not its addresses: it runs with far less.
    let caps: &[u64] = if cfg!(windows) { &[4, 6, 8, 10, 12, 16, 20, 25, 30, 40, 60, 120, 400] } else { &[120, 200, 400] };
    for &mb in caps {
        let t = Instant::now();
        let read = read_capped(Path::new(&engine), Path::new(&model), kind, Use::Viewer, wait, mb << 20).map(|raw| raw.tris.len());
        println!("{mb} MB: {read:?} after {:.1?}", t.elapsed());
        assert_ne!(read, Err(timeout(wait)), "{mb} MB: waited until its time");
        // There the engine ends at the first allocation that fails, whatever Open CASCADE would do.
        assert!(!cfg!(windows) || read.is_ok() || read == Err(memory()), "{mb} MB: {read:?}");
        assert!(t.elapsed() < Duration::from_secs(20), "{mb} MB: {:?}", t.elapsed());
    }
}
