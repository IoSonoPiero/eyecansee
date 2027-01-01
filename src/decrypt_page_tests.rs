//! Decrypt in the app without a screen. Every password here is made up.

use eframe::egui::{Event, Key};

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::settings::Show;

const RIGHT: &str = "Zq9-made-up-right";
const WRONG: &str = "Xk7-made-up-wrong";

fn typed(h: &mut Harness, text: &str) {
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.frame(vec![Event::Text(text.to_string())]);
    h.key(Key::Enter);
}

/// An encrypted file in the grid: Enter asks its password; a wrong one is said in the window; the
/// right one gives the file back beside the one that was there, which stays. Neither password in
/// the log. Two chosen, or a file not encrypted: off, with why.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn decrypted_from_the_grid() {
    let log = std::env::temp_dir().join(format!("eyecansee-decrypt-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    if own_folder_with("decrypt_page::tests::decrypted_from_the_grid", &[("EYECANSEE_LOG", log.as_os_str())]) {
        let _ = std::fs::remove_file(&log);
        return;
    }
    let dir = folder("decrypt-grid", &["a.png"]);
    crypt::encrypt(&[dir.join("a.png")], &dir.join("a.png.age"), &RIGHT.to_string().into(), true, &Default::default()).unwrap();
    std::fs::write(dir.join("a.png"), b"written after, made up").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the folder");
    let (a, sealed) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
    assert_eq!(h.app.decrypted_item(Some(a.clone())).err(), Some(h.app.i18n.t("crypt-off-choice")));
    // Never encrypted twice: one entry each in the right-click menu, and in Tools off with why.
    let entry = |h: &Harness, path: &str| h.app.crypt_entries(Some(path.to_string())).into_iter().map(|e| e.unwrap().0).collect::<Vec<_>>();
    assert_eq!((entry(&h, &a), entry(&h, &sealed)), (vec![h.app.i18n.t("menu-encrypt")], vec![h.app.i18n.t("menu-decrypt")]));
    assert_eq!(h.app.encrypted_items(Some(sealed.clone())).err(), Some(h.app.i18n.t("crypt-off-sealed")));
    h.app.marked = [a, sealed.clone()].into_iter().collect();
    assert_eq!(h.app.decrypted_item(Some(sealed)).err(), Some(h.app.i18n.t("crypt-off-choice")));
    assert_eq!(h.app.encrypted_items(None).err(), Some(h.app.i18n.t("crypt-off-sealed-some")));
    h.app.open_encrypt(None);
    assert!(h.app.crypt.encrypt.is_none(), "an encrypted file asked about again");
    h.app.marked.clear();
    h.app.activate(1);
    h.frame(Vec::new());
    assert!(h.app.crypt.decrypt.is_some() && h.app.viewing.is_none(), "the viewer in place of the password");
    typed(&mut h, WRONG);
    h.until(|a| a.crypt.job.is_none() && a.crypt.decrypt.as_ref().is_some_and(|w| w.wrong && !w.trying), "the wrong password said");
    assert!(h.app.notice.is_none() && h.app.crypt.decrypt.as_ref().unwrap().typed.is_empty());
    h.keep_painted = true;
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t("crypt-err-password")), "{:?}", h.painted);
    typed(&mut h, RIGHT);
    h.until(|a| !a.crypt.asking() && a.notice.is_some() && a.files().len() == 3, "decrypted");
    assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), b"written after, made up", "the file there was written over");
    assert!(dir.join("a (2).png").exists() && dir.join("a.png.age").exists());
    let said = crate::save_dialogs::plain(&h.app.notice.as_ref().unwrap().text);
    assert!(said.contains("a (2).png"), "{said}");
    let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
    assert!(log.contains("decrypt: not the password") && !log.contains(RIGHT) && !log.contains(WRONG), "{log}");
}

/// Cancel while the password is tried: the window goes, and what comes after says nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn cancelled_at_the_password() {
    if crate::audit_family_1::own_folder("decrypt_page::tests::cancelled_at_the_password") {
        return;
    }
    let dir = folder("decrypt-cancel", &[]);
    std::fs::write(dir.join("a.png.age"), b"made up").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the folder");
    h.app.activate(0);
    let (ctx, base, file) = (h.ctx.clone(), h.app.base.clone(), h.app.crypt.decrypt.as_ref().unwrap().file.clone());
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    h.app.start_crypt(&ctx, base, (vec![file], false), move |_| {
        let _ = rx.recv();
        Ended::Decrypted(Err(crypt::Error::WrongPassword))
    });
    h.app.crypt.decrypt.as_mut().unwrap().trying = true;
    h.frame(Vec::new());
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.crypt.asking());
    drop(tx);
    h.until(|a| a.crypt.job.is_none(), "ended");
    assert!(h.app.notice.is_none() && !h.app.crypt.asking(), "something said after Cancel");
}

/// The viewer and its slideshow go past the encrypted files; the grid has them with Show all
/// only, and counts them apart. One opened from outside asks its password over the grid.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn never_in_the_viewer() {
    if crate::audit_family_1::own_folder("decrypt_page::tests::never_in_the_viewer") {
        return;
    }
    let dir = folder("decrypt-viewer", &["a.png", "c.png"]);
    std::fs::write(dir.join("b.png.age"), b"made up").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 3, "the folder");
    h.keep_painted = true;
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t_args("status-encrypted", &[("n", "1")])), "not counted");
    h.app.activate(0);
    for (key, shown) in [(Key::ArrowRight, 2), (Key::ArrowLeft, 0)] {
        h.key(key);
        h.frame(Vec::new());
        assert_eq!(h.app.viewing, Some(shown));
    }
    // One that takes the place of the file shown.
    h.app.viewing = Some(1);
    h.frame(Vec::new());
    assert_eq!(h.app.viewing, Some(2));
    h.app.viewing = None;
    for (show, seen) in [(Show::All, true), (Show::Images, false), (Show::Videos, false), (Show::Audio, false)] {
        assert_eq!(show.allows("a/b.png.age"), seen, "{show:?}");
    }
    for show in [Show::All, Show::Images] {
        let mut h = Harness::start_with(&dir.join("b.png.age").display().to_string(), |s| s.show = show);
        h.until(|a| a.crypt.decrypt.is_some(), "the password asked");
        assert!(h.app.viewing.is_none(), "{show:?}");
    }
}
