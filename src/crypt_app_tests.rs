//! The windows and the job, in the app without a screen. Every password here is made up.

use std::sync::atomic::Ordering;

use eframe::egui::{Key, ViewportCommand};

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder, own_folder_with};

const PASSWORD: &str = "Zq9-made-up-pässwörd";

/// The window of Encrypt open on `name`, both fields filled.
pub(crate) fn asked(h: &mut Harness, name: &str) {
    let path = format!("{}{name}", h.app.dir);
    h.app.open_encrypt(Some(path));
    h.until(|a| a.crypt.encrypt.as_ref().is_some_and(|w| w.settled && w.promise.get().is_some()), "the window");
    let w = h.app.crypt.encrypt.as_mut().unwrap();
    (w.first, w.again) = (PASSWORD.into(), PASSWORD.into());
    h.frame(Vec::new());
}

/// The text `id` painted, pressed; the last one painted (a button is under the texts).
pub(crate) fn press(h: &mut Harness, id: &str) {
    let text = h.app.i18n.t(id);
    h.keep_painted = true;
    // Twice: a box is measured before it is drawn.
    (0..2).for_each(|_| h.frame(Vec::new()));
    let at = h.painted.iter().rev().find(|(t, _)| *t == text).unwrap_or_else(|| panic!("{id} not painted: {:?}", h.painted)).1.center();
    h.click(at);
}

fn names(h: &Harness) -> Vec<String> {
    let dir = std::path::Path::new(&h.app.base).join(&h.app.dir);
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| !n.starts_with('.')).collect();
    names.sort();
    names
}

/// S6: on a phone, a server, through gvfs or on a share of the network, off with why; also in a
/// trash, in the viewer, with nothing chosen and with a job under way.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn off_where_it_cannot_be() {
    if own_folder("crypt_app::tests::off_where_it_cannot_be") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-off", &["a.png"]));
    let why = |h: &Harness, path: &str| h.app.encrypted_items(Some(path.to_string())).err();
    let a = h.app.files()[0].path.clone();
    assert_eq!(why(&h, &a), None);
    let place = Some(h.app.i18n.t("crypt-off-place"));
    let base = h.app.base.clone();
    for away in ["mtp://made-up/", "sftp://made.up/", "ftp://made.up/", "ftps://made.up/"] {
        h.app.base = away.into();
        assert_eq!(why(&h, "x/a.png"), place, "{away}");
    }
    h.app.base = base;
    #[cfg(target_os = "linux")]
    assert_eq!(why(&h, "run/user/1000/gvfs/mtp:host=made-up/a.png"), place, "gvfs");
    crate::watch::AS_NETWORK.set(true);
    assert_eq!(why(&h, &a), place, "a share of the network");
    // Said on the entry, which does nothing: also asked otherwise, no window.
    assert!(matches!(&h.app.crypt_entries(Some(a.clone()))[..], [Some((_, _, Act::Off(w)))] if Some(w) == place.as_ref()));
    h.app.open_encrypt(Some(a.clone()));
    assert!(h.app.crypt.encrypt.is_none(), "the window on a share");
    crate::watch::AS_NETWORK.set(false);
    assert_eq!(why(&h, &format!("{}{}/a.png", h.app.dir, source::TRASH_DIR)), Some(h.app.i18n.t("tb-off-trash")));
    h.app.cursor = false;
    assert_eq!(h.app.encrypted_items(None).err(), Some(h.app.i18n.t("tb-off-nothing")));
    h.app.viewing = Some(0);
    assert_eq!(why(&h, &a), Some(h.app.i18n.t("tb-off-viewer")));
    h.app.viewing = None;
    h.app.crypt.job = Some(made_up(&h, Phase::Encrypting));
    assert_eq!(why(&h, &a), Some(h.app.i18n.t("tb-off-busy")));
}

/// S6 for every item, not for the folder they are in alone: one that is a share of the network, or
/// holds one.
#[cfg(target_os = "linux")]
#[test]
fn off_for_any_item_elsewhere() {
    if own_folder("crypt_app::tests::off_for_any_item_elsewhere") {
        return;
    }
    let dir = folder("crypt-off-any", &["a.png"]);
    std::fs::create_dir_all(dir.join("Trip/NAS")).unwrap();
    let mut h = Harness::new(&dir);
    let place = Some(h.app.i18n.t("crypt-off-place"));
    let (a, trip) = (h.app.files()[0].path.clone(), format!("{}Trip/", h.app.dir));
    let off = |h: &mut Harness, items: &[&String]| {
        h.app.marked = items.iter().map(|p| p.to_string()).collect();
        h.app.encrypted_items(Some(items[0].clone())).err()
    };
    assert_eq!(off(&mut h, &[&a, &trip]), None);
    let real = dir.canonicalize().unwrap();
    for (inside, kind, why) in [("Trip/NAS", "cifs", &place), ("Trip", "fuse.sshfs", &place), ("Trip/NAS", "ext4", &None), ("Other", "cifs", &None)] {
        crate::crypt::MOUNTS.set(Some(format!("made-up {}/{inside} {kind} rw 0 0\n", real.display())));
        assert_eq!(off(&mut h, &[&a, &trip]), *why, "{inside}, {kind}");
    }
}

/// Encrypt is off while another job reads or writes files, which would read what is written over
/// them; Decrypt, which destroys nothing, is not.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn off_with_files_in_use() {
    if own_folder("crypt_app::tests::off_with_files_in_use") {
        return;
    }
    let dir = folder("crypt-in-use", &["a.png"]);
    std::fs::write(dir.join("b.age"), b"made up").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the folder");
    let (a, sealed) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
    let busy = Some(h.app.i18n.t("tb-off-busy"));
    let off = |h: &Harness| (h.app.encrypted_items(Some(a.clone())).err(), h.app.decrypted_item(Some(sealed.clone())).err());
    assert_eq!(off(&h), (None, None));
    for cut in [false, true] {
        h.app.transfer = Some((Arc::default(), cut, String::new(), String::new()));
        assert_eq!(off(&h), (busy.clone(), None), "a copy or a move");
        h.app.open_encrypt(Some(a.clone()));
        assert!(h.app.crypt.encrypt.is_none());
    }
    h.app.transfer = None;
    h.app.paste_ask = Some(crate::file_dialogs::PasteAsk { dir: String::new(), conflicts: None, files: Default::default(), choices: Default::default(), all: false, what: None, dropped: false });
    assert_eq!(off(&h), (busy.clone(), None), "a copy about to start");
    h.app.paste_ask = None;
    h.app.batch = Some(crate::batch_page::running(&h.app.dir, vec![a.clone()]).0);
    assert_eq!(off(&h), (busy.clone(), None), "a conversion");
    h.app.batch = None;
    h.app.ending.quit_jobs.saves.push(Default::default());
    assert_eq!(off(&h), (busy, None), "a Save as…");
    h.app.ending.quit_jobs.saves.clear();
    assert_eq!(off(&h), (None, None));
}

/// A password typed does not come back in the same window opened later: Ctrl+Z in its fields, and
/// the eye, gave it back until the program was closed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_z_does_not_give_the_password_back() {
    if own_folder("crypt_app::tests::ctrl_z_does_not_give_the_password_back") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-undo", &["a.png"]));
    let a = h.app.files()[0].path.clone();
    let mut clock = 1000.0;
    // egui keeps a step to go back to once the text has been still for a second.
    let mut still = |h: &mut Harness| {
        for _ in 0..4 {
            clock += 1.0;
            h.clock = Some(clock);
            h.frame(Vec::new());
        }
    };
    let typed = |h: &Harness| h.app.crypt.encrypt.as_ref().map(|w| format!("{}{}", w.first, w.again)).unwrap();
    for turn in 0..2 {
        h.app.open_encrypt(Some(a.clone()));
        h.until(|a| a.crypt.encrypt.as_ref().is_some_and(|w| w.settled), "the sidecars");
        still(&mut h);
        for field in ["the password", "written again"] {
            assert!(h.ctx.text_edit_focused(), "{field}: no keyboard");
            h.key_with(Key::Z, eframe::egui::Modifiers::COMMAND);
            still(&mut h);
            assert_eq!(typed(&h).matches(PASSWORD).count(), usize::from(field == "written again"), "{turn}, {field}: the password is back");
            h.frame(vec![eframe::egui::Event::Text(PASSWORD.into())]);
            still(&mut h);
            h.key(Key::Tab);
            still(&mut h);
        }
        assert_eq!(typed(&h), PASSWORD.repeat(2));
        h.key(Key::Escape);
        still(&mut h);
        assert!(h.app.crypt.encrypt.is_none());
    }
}

/// D263: the sidecar of a photo goes with it, seen before (two items, one archive, the photo's name)
/// and destroyed with it; decrypted, both are back. One shared with a photo not chosen stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_photo_takes_its_sidecar() {
    if own_folder("crypt_app::tests::a_photo_takes_its_sidecar") {
        return;
    }
    for side in ["a.xmp", "a.CR2.xmp"] {
        let dir = folder(&format!("crypt-{side}"), &[]);
        for name in ["a.CR2", "b.CR2", "c.CR2", "c.NEF", "c.xmp", side] {
            std::fs::write(dir.join(name), format!("made up, {name}")).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 4, "the folder");
        // No sidecar, and one that is also of c.NEF, not chosen.
        for (name, wanted) in [("b.CR2", "b.CR2.age"), ("c.CR2", "c.CR2.age")] {
            let path = format!("{}{name}", h.app.dir);
            h.app.open_encrypt(Some(path));
            h.until(|a| a.crypt.encrypt.as_ref().is_some_and(|w| w.settled), "the sidecars");
            h.keep_painted = true;
            (0..2).for_each(|_| h.frame(Vec::new()));
            // The one that stays is named before anything is encrypted.
            assert_eq!(h.painted.iter().any(|(t, _)| t.contains("c.xmp")), name == "c.CR2", "{name}: {:?}", h.painted);
            assert_eq!(h.app.crypt.encrypt.take().unwrap().name, wanted);
        }
        asked(&mut h, "a.CR2");
        assert_eq!(h.app.crypt.encrypt.as_ref().unwrap().name, "a.zip.age");
        h.keep_painted = true;
        (0..2).for_each(|_| h.frame(Vec::new()));
        let said = crate::save_dialogs::plain(&h.app.i18n.t_args("crypt-items", &[("n", "2")]));
        assert!(h.painted.iter().any(|(t, _)| said.contains(t.trim()) && t.contains('2')), "{:?}", h.painted);
        press(&mut h, "crypt-go-destroy");
        h.until(|a| a.crypt.job.is_none() && a.notice.is_some(), "encrypted");
        assert_eq!(names(&h), ["a.zip.age", "b.CR2", "c.CR2", "c.NEF", "c.xmp"], "{side} left in clear");
        crate::crypt::decrypt(&dir.join("a.zip.age"), &dir, &PASSWORD.to_string().into(), &Default::default()).unwrap();
        for name in ["a.CR2", side] {
            assert_eq!(std::fs::read_to_string(dir.join("a").join(name)).unwrap(), format!("made up, {name}"));
        }
    }
}

/// Between the window and its button a sidecar can become also of a photo not chosen: it is read again
/// then, stays, and the report says so.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_sidecar_shared_since_the_window_opened() {
    if own_folder("crypt_app::tests::a_sidecar_shared_since_the_window_opened") {
        return;
    }
    let dir = folder("crypt-shared-since", &[]);
    for name in ["a.CR2", "a.xmp", "a.CR2.xmp"] {
        std::fs::write(dir.join(name), format!("made up, {name}")).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the folder");
    asked(&mut h, "a.CR2");
    std::fs::write(dir.join("a.NEF"), b"made up").unwrap();
    press(&mut h, "crypt-go-destroy");
    h.until(|a| a.crypt.job.is_none() && a.notice.is_some(), "encrypted");
    assert_eq!(names(&h), ["a.NEF", "a.xmp", "a.zip.age"]);
    let n = h.app.notice.clone().unwrap();
    let stays = crypt_said::staying(&h.app.i18n, &["a.xmp".into()]);
    let said = crate::save_dialogs::plain(&stays);
    assert!(n.warning && crate::save_dialogs::plain(&n.text).contains(&said), "{}", n.text);
}

/// An encryption with Destroy, or a decryption, that never ends, no thread behind it.
pub(crate) fn made_up(h: &Harness, phase: Phase) -> Job {
    let job = Job { progress: Arc::default(), base: h.app.base.clone(), dir: h.app.dir.clone(), items: Vec::new(), destroy: phase != Phase::Decrypting };
    *job.progress.phase.lock().unwrap() = phase;
    job
}

/// The whole way: the window with Destroy chosen, where Enter from a field destroys nothing, then
/// its button; the original out of the grid, the encrypted file in it, the report. The password in
/// no file of the run and not in the log.
#[test]
fn encrypted_and_destroyed() {
    let log = std::env::temp_dir().join(format!("eyecansee-crypt-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    if own_folder_with("crypt_app::tests::encrypted_and_destroyed", &[("EYECANSEE_LOG", log.as_os_str())]) {
        let _ = std::fs::remove_file(&log);
        return;
    }
    let mut h = Harness::new(&folder("crypt-whole", &["a.png", "b.png"]));
    asked(&mut h, "a.png");
    assert!(h.ctx.text_edit_focused(), "the keyboard not in the password");
    assert_eq!(h.app.help_spot(&h.ctx), crypt_said::HELP);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.crypt.encrypt.is_some() && h.app.crypt.job.is_none(), "Enter destroyed the originals");
    press(&mut h, "crypt-go-destroy");
    h.until(|a| a.crypt.job.is_none() && a.notice.is_some() && a.files().len() == 2, "encrypted");
    assert_eq!(names(&h), ["a.png.age", "b.png"]);
    h.until(|a| a.files().iter().map(|f| source::name(&f.path)).eq(["a.png.age", "b.png"]), "the grid");
    let n = h.app.notice.clone().unwrap();
    assert_eq!((n.title, n.warning), (h.app.i18n.t("crypt-done-title"), false), "{}", n.text);
    assert!(h.app.crypt.encrypt.is_none());
    h.key(Key::Escape);
    assert!(h.close());
    drop(h);
    let run = crate::audit_family_1::guard();
    let mut todo = vec![run];
    while let Some(dir) = todo.pop() {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.is_dir() {
                todo.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                assert!(!bytes.windows(PASSWORD.len()).any(|w| w == PASSWORD.as_bytes()), "the password in {}", path.display());
            }
        }
    }
    let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
    assert!(log.contains("encrypt: 1 items") && !log.contains(PASSWORD), "{log}");
}

/// From the password Tab goes to where it is written again, then to the choice.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_from_the_password() {
    if own_folder("crypt_app::tests::tab_from_the_password") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-tab", &["a.png"]));
    let a = h.app.files()[0].path.clone();
    h.app.open_encrypt(Some(a));
    h.until(|a| a.crypt.encrypt.as_ref().is_some_and(|w| w.settled), "the sidecars");
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.frame(vec![eframe::egui::Event::Text(PASSWORD.into())]);
    h.key(Key::Tab);
    h.frame(Vec::new());
    h.frame(vec![eframe::egui::Event::Text(PASSWORD.into())]);
    let w = h.app.crypt.encrypt.as_ref().unwrap();
    assert_eq!((w.first.as_str(), w.again.as_str()), (PASSWORD, PASSWORD));
    h.key(Key::Tab);
    h.frame(Vec::new());
    h.key(Key::ArrowDown);
    h.key(Key::Space);
    h.frame(Vec::new());
    assert!(!h.app.crypt.encrypt.as_ref().unwrap().destroy, "Keep not chosen from the keyboard");
}

/// Enter encrypts when the originals are kept; Esc closes the window and nothing is done.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn kept_and_cancelled() {
    if own_folder("crypt_app::tests::kept_and_cancelled") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-kept", &["a.png"]));
    asked(&mut h, "a.png");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.crypt.asking() && h.app.crypt.job.is_none());
    asked(&mut h, "a.png");
    h.app.crypt.encrypt.as_mut().unwrap().destroy = false;
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.until(|a| a.crypt.job.is_none() && a.notice.is_some(), "encrypted");
    assert_eq!(names(&h), ["a.png", "a.png.age"]);
}

/// The ✕ during a job asks first, with the words of what it is doing; Close EyeCanSee cancels it
/// and waits for its end, as long as it takes while an original is being destroyed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_asks_and_waits() {
    if own_folder("crypt_app::tests::the_x_asks_and_waits") {
        return;
    }
    use crate::quit_jobs::Job::{Decrypt, Destroy, Encrypt};
    for (phase, job) in [(Phase::Encrypting, Encrypt), (Phase::Checking, Encrypt), (Phase::Destroying, Destroy), (Phase::Decrypting, Decrypt)] {
        let mut h = Harness::new(&folder("crypt-quit", &["a.png"]));
        h.app.crypt.job = Some(made_up(&h, phase));
        h.frame(Vec::new());
        assert_eq!(h.app.quit_jobs(), [job]);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "{phase:?}: closed without asking");
        h.key(Key::Escape);
        assert!(!h.app.ending.quit_jobs.asking && !h.app.crypt.job.as_ref().unwrap().cancelled(), "{phase:?}: Keep changed something");
        h.clock = Some(1000.0);
        assert!(!h.close());
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.crypt.job.as_ref().unwrap().cancelled(), "{phase:?}: not cancelled");
        // Later than `CLOSE_AT_MOST`.
        h.clock = Some(1100.0);
        let mut sent = Vec::new();
        for _ in 0..2 {
            h.frame(Vec::new());
            sent.extend(h.commands.clone());
        }
        assert_eq!(sent.contains(&ViewportCommand::Close), job != Destroy, "{phase:?}: {sent:?}");
        if job == Destroy {
            // The ✕ once more: offered to close anyway (audit 30/12 N52.3); Keep waiting changes nothing.
            *h.app.crypt.job.as_ref().unwrap().progress.name.lock().unwrap() = "made up.jpg".into();
            h.keep_painted = true;
            for (lang, says) in [("en", "made up.jpg: the original may stay on the disk half overwritten. The encrypted file has already been checked."), ("it", "made up.jpg: l'originale può restare sul disco sovrascritto a metà. Il file cifrato è già controllato.")] {
                h.app.i18n = crate::I18n::new(lang);
                assert!(!h.close() && h.app.ending.quit_jobs.stuck, "the ✕ while it waits: closed, or nothing asked");
                (0..3).for_each(|_| h.frame(Vec::new()));
                assert!(h.visible(says) && h.app.asking(), "{says}: {:?}", h.painted);
                h.key(Key::Enter);
                h.frame(Vec::new());
                assert!(!h.app.ending.quit_jobs.stuck && !h.commands.contains(&ViewportCommand::Close) && h.app.ending.quit_jobs.waits(), "Keep waiting");
            }
            h.app.tx.send(Msg::Crypt(Box::new(Ended::Broken))).unwrap();
            h.frame(Vec::new());
            sent.extend(h.commands.clone());
            h.frame(Vec::new());
            sent.extend(h.commands.clone());
            assert!(sent.contains(&ViewportCommand::Close), "not closed at its end");
        }
    }
}

/// Audit 30/12 N52.3: Close anyway while an original is being destroyed on a disk that does not answer:
/// EyeCanSee closes at once.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_while_destroying() {
    if own_folder("crypt_app::tests::closed_anyway_while_destroying") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-quit-anyway", &["a.png"]));
    h.app.crypt.job = Some(made_up(&h, Phase::Destroying));
    h.frame(Vec::new());
    for stuck in [false, true] {
        assert!(!h.close());
        assert_eq!((h.app.ending.quit_jobs.asking, h.app.ending.quit_jobs.stuck), (!stuck, stuck));
        (0..3).for_each(|_| h.frame(Vec::new()));
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        if !stuck {
            h.frame(Vec::new());
        }
    }
    assert!(h.commands.contains(&ViewportCommand::Close) && h.close(), "still open: {:?}", h.commands);
    assert!(h.app.crypt.job.is_some());
}

/// Cancel in the box stops the job, and nothing is said; a job started in a place left meanwhile
/// ends all the same, and the items of the place open now are not touched.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn cancelled_or_left_behind() {
    if own_folder("crypt_app::tests::cancelled_or_left_behind") {
        return;
    }
    let mut h = Harness::new(&folder("crypt-cancel", &["a.png"]));
    h.app.crypt.job = Some(made_up(&h, Phase::Encrypting));
    press(&mut h, "delete-no");
    assert!(h.app.crypt.job.as_ref().unwrap().progress.cancel.load(Ordering::Relaxed), "Cancel did nothing");
    h.app.tx.send(Msg::Crypt(Box::new(Ended::Encrypted(Err(Error::Stopped))))).unwrap();
    h.frame(Vec::new());
    assert!(h.app.crypt.job.is_none() && h.app.notice.is_none(), "Cancel said something");
    // Stopped too late (audit 30/12 X30b.2): what was made is there, touched by another program or not on
    // the disk for sure, and is said, in the grid too.
    std::fs::write(std::path::Path::new(&h.app.base).join(&h.app.dir).join("a.png.age"), b"made up").unwrap();
    for (n, ended) in [Ended::Encrypted(Err(Error::Changed("/made/up/a.png.age".into()))), Ended::Decrypted(Err(Error::Write(std::io::Error::other("made up"))))].into_iter().enumerate() {
        let job = made_up(&h, if n == 0 { Phase::Checking } else { Phase::Decrypting });
        job.cancel();
        h.app.crypt.job = Some(job);
        h.app.tx.send(Msg::Crypt(Box::new(ended))).unwrap();
        h.frame(Vec::new());
        assert!(h.app.crypt.job.is_none() && h.app.notice.take().is_some_and(|n| n.warning), "{n}: nothing said");
        h.until(|a| a.files().len() == 2, "the grid read again");
    }
    // Cancel while the password is tried: a wrong one is nothing to say, nor to ask again.
    let job = made_up(&h, Phase::Decrypting);
    job.cancel();
    h.app.crypt.job = Some(job);
    h.app.tx.send(Msg::Crypt(Box::new(Ended::Decrypted(Err(Error::WrongPassword))))).unwrap();
    h.frame(Vec::new());
    assert!(h.app.crypt.job.is_none() && h.app.notice.is_none() && !h.app.crypt.asking(), "Cancel said something");
    std::fs::remove_file(std::path::Path::new(&h.app.base).join(&h.app.dir).join("a.png.age")).unwrap();
    h.app.relist(h.app.dir.clone());
    h.until(|a| a.files().len() == 1, "the grid read again");
    // The same paths in another place.
    let a = h.app.files()[0].path.clone();
    h.app.crypt.job = Some(Job { base: "/made/up/".into(), items: vec![(a, "/made/up/a.png".into())], ..made_up(&h, Phase::Destroying) });
    let gone = vec![PathBuf::from("/made/up/a.png")];
    let done = crypt_job::Done { path: "/made/up/a.png.age".into(), wanted: "/made/up/a.png.age".into(), files: 1, skipped: Vec::new(), stay: Vec::new(), checked: true, destroyed: Some(Default::default()), gone, traces: false };
    h.app.tx.send(Msg::Crypt(Box::new(Ended::Encrypted(Ok(done))))).unwrap();
    h.frame(Vec::new());
    assert!(h.app.crypt.job.is_none() && h.app.notice.is_some(), "its end lost");
    assert_eq!(h.app.files().len(), 1, "an item of another place taken out");
}
