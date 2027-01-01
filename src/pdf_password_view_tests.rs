use std::path::{Path, PathBuf};

use eframe::egui::{self, Key};

use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;
use crate::pdf_password::{ASK, LOCKED};

/// The password of `b.pdf`, and a wrong one: neither may be found on disk nor in the log.
const RIGHT: &str = "Zq9-pässwörd €";
const WRONG: &str = "Xk7-wrông";

/// Every file under `dir`, with its bytes.
fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else if let Ok(bytes) = std::fs::read(&p) {
            out.push((p, bytes));
        }
    }
    out
}

/// Pieces of the text of the fake engine's pages (`fake::TEXT`), read from b.pdf alone.
const TEXT_SEEN: [&str; 3] = ["of a fake inter", "national text", "Second line, caf"];

/// The window (`password_form`): the title, the file's name on its own line, what to do, and under
/// the field `under` (how long the password lasts, or that it was wrong).
fn the_window_says(h: &mut Harness, under: &str) {
    h.frame(Vec::new());
    for id in ["pdf-password-title", "pdf-password-text", under] {
        let text = h.app.i18n.t(id);
        assert!(h.visible(&text), "{id} not in the window: {:?}", h.painted.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    }
    assert!(h.visible("b.pdf"), "the file's name not on its own line");
    for id in ["pdf-password-open", "delete-no"] {
        assert!(h.visible(&h.app.i18n.t(id)), "{id} not in the window");
    }
}

/// The eye, clicked: what is typed hidden, then shown, then hidden again; the field emptied, with
/// the keyboard.
fn the_eye(h: &mut Harness) {
    h.frame(vec![egui::Event::Text(WRONG.into())]);
    h.ctx.enable_accesskit();
    let name = h.app.i18n.t("crypt-show");
    let eye = h.nodes().into_iter().find(|n| n.label() == Some(&name)).and_then(|n| n.bounds()).expect("no eye in the window");
    let eye = egui::pos2(((eye.x0 + eye.x1) / 2.0) as f32, ((eye.y0 + eye.y1) / 2.0) as f32);
    for shown in [false, true, false] {
        h.frame(Vec::new());
        assert_eq!(h.visible(WRONG), shown, "the password on screen, the eye open: {shown}");
        h.click(eye);
    }
    let ask = h.app.pdf.password.as_mut().unwrap();
    (ask.shown, ask.focus, ask.typed) = (false, true, String::new());
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

/// The password window is open, not waiting for the PDF read again.
fn asking(a: &App) -> bool {
    a.pdf.password.as_ref().is_some_and(|w| !w.trying)
}

/// `text` typed in the window's field, then Enter.
fn type_and_enter(h: &mut Harness, text: &str) {
    h.frame(Vec::new());
    h.frame(vec![egui::Event::Text(text.to_string())]);
    h.key(Key::Enter);
}

/// PDFPW (Piero, 8/12): a PDF that asks a password to be opened. In the grid the icon, its first
/// page never in the thumbnail cache, before and after the password. In the viewer the window
/// asks it; Cancel leaves the notice of before and the window comes back when the PDF is shown
/// again; with an engine before 1.4 no window. A wrong password is said in the window; the right
/// one opens the PDF, with its strip and its text. Then, with EyeCanSee closed: neither password
/// in any file of the settings, the cache, the data or the temporary folder, nor in the log
/// (`EYECANSEE_LOG`), which has the lines of the PDF.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_that_asks_a_password() {
    let log = std::env::temp_dir().join(format!("eyecansee-pdfpw-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    if own_folder_with("pdf_password_view::tests::a_pdf_that_asks_a_password", &[(fake::VAR, std::ffi::OsStr::new("1")), ("EYECANSEE_LOG", log.as_os_str())]) {
        let _ = std::fs::remove_file(&log);
        return;
    }
    let dir = folder("pdf-password", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(2, None)).unwrap();
    std::fs::write(dir.join("b.pdf"), fake::locked(fake::file(3, None), RIGHT, false)).unwrap();
    std::fs::write(dir.join("c.pdf"), fake::locked(fake::file(1, None), RIGHT, true)).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().len() == 3 && (0..3).all(|i| a.thumbs.contains_key(&i)), "the thumbnails");
    let files = h.app.files().to_vec();
    let locked = h.app.i18n.load_error(LOCKED);
    assert_eq!(locked, h.app.i18n.t("pdf-error-password"));
    assert!(h.app.thumbs[&0].is_ok(), "{:?}", h.app.thumbs[&0].as_ref().err());
    // Written by the cache's own thread: the PDF without a password gets there.
    let first = files[0].clone();
    h.until(|a| crate::thumbcache::load(&a.base, &first).is_some(), "the PDF without a password in the cache");
    for i in [1, 2] {
        // The grid keeps the error's id, for its lock (#425).
        assert_eq!(h.app.thumbs[&i].as_ref().err().and_then(|e| crate::grid::locked_sign(e)), Some(crate::icons::Icon::Lock), "{}", files[i].path);
        assert!(crate::thumbcache::load(&h.app.base, &files[i]).is_none(), "{} in the cache", files[i].path);
    }

    // The window, on the PDF shown; Cancel: the notice of before, not asked again while shown.
    h.app.activate(1);
    h.until(asking, "the window");
    assert_eq!(h.app.full.get(&1).and_then(|r| r.as_ref().err()).map(String::as_str), Some(ASK));
    the_window_says(&mut h, "password-note");
    assert!(h.app.now_keys(&h.ctx).contains(&"hint-asking"), "Enter and Esc of the window not under Now in the Keys list");
    h.key(Key::Escape);
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert!(h.app.pdf.password.is_none(), "asked again after Cancel");
    assert_eq!(h.app.viewing, Some(1), "Esc closed the viewer too");
    assert!(h.app.viewer_error().is_some_and(|e| e.contains(&h.app.i18n.t("pdf-error-password"))), "{:?}", h.app.viewer_error());
    // An engine before 1.4: the notice, no window.
    h.key(Key::ArrowRight);
    h.until(|a| a.viewing == Some(2) && a.full.get(&2).is_some_and(|r| r.as_ref().err().is_some_and(|e| *e == locked)), "the PDF for an old engine");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert!(h.app.pdf.password.is_none(), "a window with an old engine");
    // Shown again: asked again.
    h.key(Key::ArrowLeft);
    h.until(|a| a.viewing == Some(1) && asking(a), "the window again");
    // The field has the keyboard, not the toolbar's button that egui moved it to with the ←.
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.ctx.text_edit_focused(), "the field without the keyboard after ←");

    // Wrong, said in the window; right, the PDF opens.
    type_and_enter(&mut h, WRONG);
    h.until(|a| asking(a) && a.pdf.password.as_ref().is_some_and(|w| w.wrong), "the wrong password said");
    the_window_says(&mut h, "pdf-password-wrong");
    assert!(!h.visible(&h.app.i18n.t("password-note")), "the note with the wrong password");
    the_eye(&mut h);
    type_and_enter(&mut h, RIGHT);
    let b = files[1].path.clone();
    h.until(|a| a.pdf.password.is_none() && a.pdf.docs.contains_key(&b), "the PDF opened");
    assert_eq!(h.app.pdf.docs[&b].doc.pages, 3);
    h.until(|a| a.pdf.docs[&b].strip.thumbs.get(&0).is_some_and(|t| t.picture.is_some()), "the strip");
    h.until(|a| a.pdf.docs[&b].text.pages.contains_key(&0), "the text of the first page");
    let read = h.app.pdf.docs[&b].text.pages[&0].text(0..usize::MAX);
    assert!(TEXT_SEEN.iter().all(|t| read.contains(t)), "the test looks for a text not read: {read:?}");
    let find = crate::pdf_text::TextAsk::Find { first: 0, count: 3, query: "fake".into() };
    h.app.pdf.docs.get_mut(&b).unwrap().text.ask(find);
    h.until(|a| a.pdf.docs[&b].text.asking.is_none() && a.pdf.docs[&b].text.queue.is_empty(), "the search answered");

    // Back in the grid, its thumbnail asked again: the icon still, nothing in the cache.
    h.app.close_viewer();
    h.app.on_forgotten(vec![b.clone()]);
    h.until(|a| a.thumbs.contains_key(&1), "the thumbnail asked again");
    assert_eq!(h.app.thumbs[&1].as_ref().err().and_then(|e| crate::grid::locked_sign(e)), Some(crate::icons::Icon::Lock), "the lock, also once opened");
    assert!(crate::thumbcache::load(&h.app.base, &files[1]).is_none(), "the first page of the PDF opened with a password in the cache");
    // Seen again in the same session: no window.
    h.app.activate(1);
    h.until(|a| a.pdf.docs.contains_key(&b) && a.full.get(&1).is_some_and(Result::is_ok), "the PDF opened again");
    assert!(h.app.pdf.password.is_none());
    let base = h.app.base.clone();
    h.app.close_viewer();
    assert!(h.close(), "closed");
    drop(h);
    nothing_kept(&base, &files);
}

/// With EyeCanSee closed: no first page of the locked PDFs (`files` 1 and 2) in the thumbnail
/// cache, neither password in any file of the run's folders, nor in the log.
fn nothing_kept(base: &str, files: &[crate::source::File]) {
    // After the cache's thread has written all it was given (it does one thing after another).
    let (tx, rx) = std::sync::mpsc::channel();
    crate::thumbcache::forget(base, Vec::new(), move || tx.send(()).unwrap());
    rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
    for f in &files[1..] {
        assert!(crate::thumbcache::load(base, f).is_none(), "{} in the cache", f.path);
    }
    // The strip's thumbnails neither: of the whole session, a.pdf's thumbnail alone in the cache.
    let cached: Vec<String> = crate::thumbcache::entries(base).into_iter().map(|f| f.path).collect();
    assert_eq!(cached, [files[0].path.clone()], "more than a.pdf's thumbnail in the cache");
    assert_eq!(crate::thumbcache::stats().0, 1, "thumbnails of another source in the cache");

    let run = crate::audit_family_1::guard();
    let on_disk = files_under(&run);
    // The thumbnails of a test binary in its temporary folder (`thumbcache::cache_dir`), here the run's.
    let cache = crate::thumbcache::cache_dir().unwrap().canonicalize().unwrap();
    assert!(cache.starts_with(&run) && on_disk.iter().any(|(p, _)| p.starts_with(&cache)), "nothing in the cache {}: the test looks at nothing", cache.display());
    for (path, bytes) in &on_disk {
        for secret in [RIGHT, WRONG] {
            assert!(!holds(bytes, secret), "{secret:?} in {}", path.display());
        }
        // The text read for the selection and the search (`fake::TEXT`), of no file but b.pdf.
        for text in TEXT_SEEN {
            assert!(!holds(bytes, text), "the PDF's text {text:?} in {}", path.display());
        }
    }
    let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
    assert!(log.contains("pdf: password given for"), "the log has not the PDF's lines:\n{log}");
    for secret in [RIGHT, WRONG].into_iter().chain(TEXT_SEEN) {
        assert!(!log.contains(secret), "{secret:?} in the log:\n{log}");
    }
}
