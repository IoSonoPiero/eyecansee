//! EyeCanSee ending during a Save with no ✕ before it (`save_end`): its window dead by itself, as by
//! winit's panic when X goes or `on_exit` when its Wayland connection is cut, or SIGTERM. The write is
//! held half way (`meanwhile::held`): it goes on only once the end waits for it, so without that wait
//! the photo stays the one from before; or never, the limit past already. No clock decides.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::closing_tests::{close_anyway, turned_in_the_grid, writing};
use super::leave_tests::size;
use super::left_tests::{bytes, names};
use crate::audit_family_1::{Harness, guard, own_folder, own_folder_phases, phase};
use crate::replace::seen::meanwhile::{Held, once};
use crate::save_end::{WAITS, ends_in};

/// `writes` go on once the end waits for them, and have the time they need.
fn go_as_it_waits(writes: Vec<Held>) {
    ends_in(crate::test_wait::limit(crate::test_wait::SECS));
    once(WAITS, move || writes.iter().for_each(Held::go));
}

/// Told once the end waits for the saves under way.
fn told_of_the_wait() -> Arc<AtomicBool> {
    let waited = Arc::new(AtomicBool::new(false));
    let told = waited.clone();
    once(WAITS, move || told.store(true, Ordering::SeqCst));
    waited
}

/// Something of a.png is left hidden in `dir`.
fn half_way(dir: &Path) -> bool {
    names(dir).iter().any(|n| n.starts_with(".a.png"))
}

/// The app dropped, by a panic too (one more inside the drop would end this process), and with three
/// photos of the grid, two of them not begun: every photo is whole under its name, turned.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_window_dies_during_a_save() {
    if own_folder("save_dialogs::window_gone_tests::the_window_dies_during_a_save") {
        return;
    }
    for how in ["dropped", "panic", "grid"] {
        let name = format!("gone-{how}");
        let (dir, mut h, writes) = if how == "grid" {
            turned_in_the_grid(&name)
        } else {
            let (dir, h, write) = writing(&name);
            (dir, h, vec![write])
        };
        let photos = &["a.png", "b.png", "c.png"][..writes.len()];
        go_as_it_waits(writes);
        h.app.ending.running = true;
        if how == "panic" {
            let gone = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let _h = h;
                panic!("made up: the display is gone");
            }));
            assert!(gone.is_err());
        } else {
            drop(h);
        }
        assert!(photos.iter().all(|n| size(&dir.join(n)) == (6, 8)), "{how}: a photo from before");
        assert!(!half_way(&dir), "{how}: {:?}", names(&dir));
    }
}

/// The Wayland connection cut as the session ends: `on_exit` first, with no ✕ before it, then the drop.
/// From the viewer and with three photos of the grid: every photo is whole under its name, turned.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_connection_is_cut_during_a_save() {
    // One for each process, which ends a few seconds after `on_exit` (`process_end`).
    if own_folder_phases("save_dialogs::window_gone_tests::the_connection_is_cut_during_a_save", &[], &["shown", "grid"]) {
        return;
    }
    let (dir, mut h, writes) = if phase() == "grid" {
        turned_in_the_grid("cut-grid")
    } else {
        let (dir, h, write) = writing("cut-shown");
        (dir, h, vec![write])
    };
    let photos = &["a.png", "b.png", "c.png"][..writes.len()];
    go_as_it_waits(writes);
    h.app.ending.running = true;
    eframe::App::on_exit(&mut h.app);
    drop(h);
    assert!(photos.iter().all(|n| size(&dir.join(n)) == (6, 8)), "a photo from before");
    assert!(!half_way(&dir), "{:?}", names(&dir));
}

/// The connection cut during a Save to a phone: saved while the end waits for it, the photo is still in
/// `App::saving`, no frame having come since, and for that the session of the phone was left open as
/// EyeCanSee ended. It is closed. On mtp-rs's virtual phone, made of folders of this computer.
#[test]
#[cfg(not(windows))]
fn the_phone_saved_to_at_the_end_is_let_go() {
    if own_folder("save_dialogs::window_gone_tests::the_phone_saved_to_at_the_end_is_let_go") {
        return;
    }
    let root = crate::audit_family_1::folder("cut-phone", &[]);
    let (serial, _) = super::closing_tests::virtual_phone(&root, "cut", &image::RgbImage::new(8, 6));
    let mut h = super::leave_tests::turned_there(Harness::open(&format!("mtp://{serial}/Internal storage/DCIM/")));
    let store = h.app.loader.as_ref().unwrap().store();
    let crate::source::Store::Mtp(phone) = &store else { panic!("not the phone") };
    let write = super::closing_tests::save_shown(&mut h);
    go_as_it_waits(vec![write]);
    h.app.ending.running = true;
    eframe::App::on_exit(&mut h.app);
    // The limit only as a net.
    let open = h.app.rt.block_on(async { tokio::time::timeout(crate::test_wait::limit(crate::test_wait::SECS), phone.session_open()).await });
    assert_eq!(size(&root.join("phone/DCIM/a.png")), (6, 8), "the photo from before");
    assert_eq!(open, Ok(false), "the session is still open");
}

/// The system may end the process while a Save is waited for: the last folder is in the settings by then.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_last_folder_is_kept_before_the_wait() {
    if own_folder("save_dialogs::window_gone_tests::the_last_folder_is_kept_before_the_wait") {
        return;
    }
    let (_, mut h, write) = writing("cut-settings");
    let settings = crate::settings::config_path("settings.json").unwrap();
    // Whatever was saved until now.
    let _ = std::fs::remove_file(&settings);
    let kept = Arc::new(std::sync::Mutex::new(None));
    let seen = kept.clone();
    ends_in(crate::test_wait::limit(crate::test_wait::SECS));
    once(WAITS, move || {
        let text = std::fs::read(&settings).unwrap_or_default();
        *seen.lock().unwrap() = serde_json::from_slice::<serde_json::Value>(&text).ok().map(|s| s["last_location"].clone());
        write.go();
    });
    h.app.ending.running = true;
    let folder = h.app.display(&h.app.dir);
    eframe::App::on_exit(&mut h.app);
    assert_eq!(*kept.lock().unwrap(), Some(folder.into()), "not in the settings as the end waits");
}

/// With no Save under way the end waits for nothing, dropped or by `on_exit`, and asks logind nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn with_no_save_the_end_is_at_once() {
    if own_folder("save_dialogs::window_gone_tests::with_no_save_the_end_is_at_once") {
        return;
    }
    let waited = told_of_the_wait();
    // The closed one last, as below.
    for closed in [false, true] {
        let mut h = Harness::new(&crate::audit_family_1::folder(&format!("no-save-{closed}"), &["a.png"]));
        h.app.ending.running = true;
        if closed {
            eframe::App::on_exit(&mut h.app);
        }
        drop(h);
        assert!(!waited.load(Ordering::SeqCst), "closed {closed}: waited");
        #[cfg(target_os = "linux")]
        assert_eq!(crate::save_end::hold::tests::asked(), 0, "closed {closed}: a shutdown held back");
    }
}

/// The folder of `file` opened again, or `file` itself (`shown`), after a Save cut short: the error bar
/// says that the file is as it was, to a screen reader too, until its ✕; read again, no more (D431).
fn said_once(file: &Path, shown: bool) {
    use crate::folder_gone::tests::LISTED;
    let dir = file.parent().unwrap();
    let mut h = Harness::start(&if shown { file.display().to_string() } else { format!("{}/", dir.display()) });
    h.ctx.enable_accesskit();
    h.until(|a| if shown { a.viewing.is_some() && a.zoom_of == a.viewing } else { !a.files().is_empty() }, "opened again");
    super::closing_tests::frames(&mut h);
    let said = h.app.i18n.t_plain("save-cut-short", &[("n", "1"), ("name", "a.png")]);
    assert_eq!(h.app.error.as_ref(), Some(&said), "shown {shown}");
    assert!(h.announced.contains(&said), "not to a screen reader: {:?}", h.announced);
    assert!(!half_way(dir), "{:?}", names(dir));
    h.app.error = None;
    let before = LISTED.get();
    h.app.tx.send(crate::loader::Msg::Changed).unwrap();
    h.until(|_| LISTED.get() > before, "read again");
    super::closing_tests::frames(&mut h);
    assert_eq!(h.app.error, None, "said again");
}

/// The Save does not end within the limit, waited for by the drop or by `on_exit`: the original is
/// whole under its name, and what was left hidden goes when the folder is opened again, which is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_past_the_limit_leaves_the_original() {
    if own_folder_phases("save_dialogs::window_gone_tests::a_save_past_the_limit_leaves_the_original", &[], &["dropped", "dropped, open", "cut", "cut, open"]) {
        return;
    }
    let cut = phase().starts_with("cut");
    let name = if cut { "late-cut" } else { "late-dropped" };
    let file = guard().join(name).join("a.png");
    if phase().ends_with("open") {
        said_once(&file, cut);
        assert_eq!(size(&file), (8, 6));
        return;
    }
    let (dir, mut h, write) = writing(name);
    let before = bytes(&file);
    let waited = told_of_the_wait();
    ends_in(Duration::ZERO);
    h.app.ending.running = true;
    if cut {
        eframe::App::on_exit(&mut h.app);
    }
    drop(h);
    assert!(waited.load(Ordering::SeqCst), "not waited for");
    assert_eq!(bytes(&file), before, "the original touched");
    assert!(half_way(&dir), "not half way: {:?}", names(&dir));
    // One limit for the process: whoever waits next does not start another.
    assert!(!crate::save_end::wait());
    // The write never goes on, as with the process ended.
    std::mem::forget(write);
}

/// "Close anyway", by the two ✕, over a save still under way, and an app of the tests, never in a
/// window: nothing is waited for.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_normal_close_waits_for_no_save() {
    if own_folder("save_dialogs::window_gone_tests::a_normal_close_waits_for_no_save") {
        return;
    }
    let waited = told_of_the_wait();
    // A wait begun by mistake ends at once.
    ends_in(Duration::ZERO);
    // The closed one last: its process ends a few seconds after (`process_end`).
    for closed in [false, true] {
        let (_, mut h, write): (_, Harness, _) = writing(&format!("gone-closed-{closed}"));
        if closed {
            close_anyway(&mut h);
            h.app.ending.running = true;
            eframe::App::on_exit(&mut h.app);
        }
        drop(h);
        assert!(!waited.load(Ordering::SeqCst), "closed {closed}: waited");
        std::mem::forget(write);
    }
}

/// SIGTERM during a Save, in a process of its own, which ends by it: the photo is whole, on a phone too,
/// whose session is closed only after; with a second signal while it is waited for; with the window
/// dying at the same time, by a panic or by `on_exit` (a Flatpak on Wayland); past the limit the
/// original is as it was, and what was left hidden goes when the folder is opened again.
#[test]
#[cfg(target_os = "linux")]
fn the_signal_comes_during_a_save() {
    use std::os::unix::process::ExitStatusExt;
    const NAME: &str = "save_dialogs::window_gone_tests::the_signal_comes_during_a_save";
    const CHILD: &str = "EYECANSEE_SIGNAL_DURING_SAVE_CHILD";
    if own_folder(NAME) {
        return;
    }
    if let Ok(how) = std::env::var(CHILD) {
        ends_by_the_signal(&how);
    }
    for how in ["saved", "phone", "twice", "both", "cut", "late"] {
        let out = std::process::Command::new(std::env::current_exe().unwrap()).args([NAME, "--exact", "--test-threads=1"]).env(CHILD, how).output().unwrap();
        assert_eq!(out.status.signal(), Some(libc::SIGTERM), "{how}: {}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let dir = guard().join(how).join(if how == "phone" { "phone/DCIM" } else { "" });
        let file = dir.join("a.png");
        assert_eq!((size(&file), half_way(&dir)), if how == "late" { ((8, 6), true) } else { ((6, 8), false) }, "{how}: {:?}", names(&dir));
        if how == "late" {
            super::closing_tests::opened_again(&file);
            assert_eq!(size(&file), (8, 6), "opened again");
        }
    }
}

#[cfg(target_os = "linux")]
fn ends_by_the_signal(how: &str) -> ! {
    let (mut h, write) = if how == "phone" {
        let root = crate::audit_family_1::folder(how, &[]);
        let (serial, _) = super::closing_tests::virtual_phone(&root, how, &image::RgbImage::new(8, 6));
        let mut h = super::leave_tests::turned_there(Harness::open(&format!("mtp://{serial}/Internal storage/DCIM/")));
        let write = super::closing_tests::save_shown(&mut h);
        (h, write)
    } else {
        let (_, h, write) = writing(how);
        (h, write)
    };
    crate::mtp::Phone::close_all_at_term(&h.app.rt);
    if how == "late" {
        ends_in(Duration::ZERO);
        std::mem::forget(write);
    } else if how == "cut" {
        // Only once both wait: the signal's wait alone does not hold `on_exit`.
        ends_in(crate::test_wait::limit(crate::test_wait::SECS));
        once(WAITS, move || once(WAITS, move || write.go()));
    } else if how == "twice" {
        ends_in(crate::test_wait::limit(crate::test_wait::SECS));
        once(WAITS, move || {
            // SAFETY: a signal to this process, listened for: it may end by it.
            unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
            write.go();
        });
    } else {
        go_as_it_waits(vec![write]);
    }
    // SAFETY: a signal to this process, which ends by it.
    unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
    if how == "both" || how == "cut" {
        h.app.ending.running = true;
        if how == "cut" {
            eframe::App::on_exit(&mut h.app);
        }
        drop(h);
        // The runtime may have gone before it closed the phones: the signal is the system's own then.
        // SAFETY: as above.
        unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
    }
    // Only a net: ended before.
    std::thread::sleep(crate::test_wait::limit(crate::test_wait::SECS));
    std::process::exit(3);
}
