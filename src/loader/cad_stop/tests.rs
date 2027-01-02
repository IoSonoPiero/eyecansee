//! With a pretend CAD engine (`occt::tests::fake`), which runs the model as a shell script: here one that
//! never ends by itself. Nothing waits on times, but on the engine's process.

use std::path::Path;

use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::test_wait::Wait;

/// The engines started on the model `file`, in order, once there are `n`.
fn engines(file: &Path, n: usize) -> Vec<i32> {
    let seen = file.with_extension("step.seen");
    let read = || std::fs::read_to_string(&seen).unwrap_or_default();
    Wait::within(60).until(&format!("{n} engines started on {file:?}"), || read().ends_with('\n') && read().lines().count() >= n);
    read().lines().map(|pid| pid.parse().unwrap()).collect()
}

fn there(pid: i32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// CADX: the engine at work on a slow model is stopped, and its place among the pictures read given back,
/// when another file is shown, the viewer is closed or the folder is read again; no error is shown,
/// and the model is read anew when it is opened again. One reading the same model for something else goes on.
#[test]
fn the_engine_of_a_model_left_is_stopped() {
    let scratch = crate::test_folders::Scratch::new("eyecansee-cad-stop");
    let engine = crate::occt::tests::fake(&scratch);
    if own_folder_with("loader::cad_stop::tests::the_engine_of_a_model_left_is_stopped", &[("EYECANSEE_OCCT", engine.as_os_str())]) {
        return;
    }
    let folder = folder("cad-stop", &["a.png"]);
    let mut h = Harness::new(&folder);
    // Written now: the grid's thumbnails would start the engine too. No frame of the window from here on.
    let script = "echo $$ >> \"$2.seen\"\necho 'eyecansee-occt-engine 1'\nexec sleep 600\n";
    let model = folder.join("b.step");
    std::fs::write(&model, script).unwrap();
    let dir = h.app.dir.clone();
    let files = ["a.png", "b.step"].map(|n| crate::source::File { path: format!("{dir}{n}"), size: std::fs::metadata(folder.join(n)).unwrap().len(), modified: String::new() }).to_vec();
    h.app.listings.insert(dir, Ok(crate::source::Listing { files, ..Default::default() }));
    h.app.full.clear();
    h.app.pending.clear();
    // A conversion of a folder that holds it, at work on the same model.
    let converted = model.clone();
    let conversion = std::thread::spawn(move || crate::occt::from_file_as(Some(converted), crate::occt_engine::Use::Batch, || crate::occt::read(script.as_bytes(), "b.step").map(drop)));
    let other = engines(&model, 1)[0];
    for (n, left) in ["another file", "closed", "read again"].into_iter().enumerate() {
        h.app.viewing = Some(1);
        h.app.prefetch_full(1);
        assert!(h.app.pending.contains(&1), "{left}: the model not asked for");
        let pid = engines(&model, n + 2)[n + 1];
        // Still the file shown: nothing stops it.
        h.app.prefetch_full(1);
        match left {
            "another file" => {
                h.app.viewing = Some(0);
                h.app.prefetch_full(0);
            }
            "closed" => h.app.close_viewer(),
            _ => h.app.drop_images(),
        }
        let wait = Wait::within(60);
        while there(pid) || !h.app.loader.as_ref().unwrap().full_ended() {
            wait.check(|| format!("{left}: the engine {pid} gone ({}), no picture being read", !there(pid)));
            h.app.receive(&h.ctx.clone());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        h.app.receive(&h.ctx.clone());
        assert!(!h.app.pending.contains(&1) && !h.app.full.contains_key(&1), "{left}: still asked for, or an error shown: {:?}", h.app.full.get(&1).map(|r| r.as_ref().map(drop)));
        assert!(there(other), "{left}: the engine of the conversion stopped too");
    }
    // SAFETY: a process started here, by its thread, which waits for it.
    unsafe { libc::kill(other, libc::SIGKILL) };
    assert!(conversion.join().unwrap().is_err());
}
