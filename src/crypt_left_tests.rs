//! The windows of the originals of a destruction cut short, in the app without a screen: a note as an
//! earlier start left it, followed by a real start (`crypt::tidy`). Names and contents are made up.

use std::path::{Path, PathBuf};

use eframe::egui;

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};

const HIDDEN: [&str; 2] = [".0123456789abcdef", ".fedcba9876543210"];

/// The originals `files` left in `dir` under a hidden name, on a disk that does not tell its files
/// (FAT), with their encrypted file when `sealed`: the note of them.
fn cut_short(dir: &Path, files: &[&str], sealed: bool) -> PathBuf {
    let named = files.iter().map(|f| {
        std::fs::write(dir.join(f), CONTENT).unwrap();
        format!("{}\0{}\0\0\0\0\0", dir.join(f).display(), CONTENT.len())
    });
    note_of(dir, files[0], &named.collect::<Vec<_>>(), sealed)
}

/// The originals `files` of `dir`, whose turn had not come, with their encrypted file: the note of them.
fn not_reached(dir: &Path, files: &[PathBuf]) -> PathBuf {
    let named = files.iter().enumerate().map(|(n, file)| {
        std::fs::write(file, CONTENT).unwrap();
        let at = file.metadata().unwrap().modified().unwrap().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let name = sum(&[sum(SEALED).as_bytes(), file.file_name().unwrap().as_encoded_bytes()].concat());
        format!("{}\0{}\0\0{at}\0{name}\0\0", dir.join(format!(".{n:016x}")).display(), CONTENT.len())
    });
    note_of(dir, "own", &named.collect::<Vec<_>>(), true)
}

const CONTENT: &[u8] = b"made-up content";
const SEALED: &[u8] = b"made-up encrypted file";

fn sum(data: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, data).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// A note of `files`, as it has each of them, in the encrypted file "<name>.age" of `dir`.
fn note_of(dir: &Path, name: &str, files: &[String], sealed: bool) -> PathBuf {
    let age = dir.join(format!("{name}.age"));
    if sealed {
        std::fs::write(&age, SEALED).unwrap();
    }
    let notes = crate::component::dir().unwrap().with_file_name("originals");
    std::fs::create_dir_all(&notes).unwrap();
    let note = notes.join(format!("{}.originals", name.trim_start_matches('.')));
    std::fs::write(&note, format!("EyeCanSee originals 4\0{}\0{}\0{}\0{}\0{}0\00\0end", age.display(), SEALED.len(), sum(SEALED), files.len(), files.concat())).unwrap();
    note
}

/// A start of EyeCanSee on `dir`.
fn start(dir: &Path) -> Harness {
    crate::crypt::tidy();
    let mut h = Harness::start(&format!("{}/", dir.display()));
    h.app.i18n = I18n::new("en");
    h.until(|a| !a.files().is_empty(), "the grid");
    h
}

/// The starts that followed the notes to their end, what they found sent to the window.
pub(super) static FOLLOWED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A start of EyeCanSee on `dir` that has followed the notes, and has nothing to ask.
fn nothing_asked(dir: &Path) {
    let followed = || FOLLOWED.load(std::sync::atomic::Ordering::SeqCst);
    let before = followed();
    let mut h = start(dir);
    h.until(|_| followed() > before, "the notes followed");
    for _ in 0..3 {
        h.frame(Vec::new());
        assert!(!h.app.crypt_left_asking() && h.app.crypt.left.waiting.is_empty(), "asked");
    }
}

/// A button of the window on top pressed with the keys: `tabs` after the highlighted one.
fn press(h: &mut Harness, tabs: usize) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    for _ in 0..tabs {
        h.key(egui::Key::Tab);
        h.frame(Vec::new());
    }
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
}

/// Told at the grid; Later, by Enter and by Esc, leaves the file and the note, and the next start asks
/// again; Delete for good… asks, on Cancel first; then the file and its note go, and nothing is asked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn later_then_deleted() {
    if own_folder("crypt_left::tests::later_then_deleted") {
        return;
    }
    let dir = folder("crypt-left", &["a.png"]);
    let note = cut_short(&dir, &HIDDEN[..1], true);
    let file = dir.join(HIDDEN[0]);
    for esc in [false, true] {
        let mut h = start(&dir);
        h.until(|a| a.crypt_left_asking() && a.asking(), "the window");
        if esc { h.key(egui::Key::Escape) } else { press(&mut h, 0) }
        assert!(!h.app.crypt_left_asking() && file.exists() && note.exists(), "Later, esc {esc}");
    }
    let mut h = start(&dir);
    h.until(|a| a.crypt_left_asking(), "the window again");
    press(&mut h, 1);
    assert!(h.app.crypt.left.deleting);
    press(&mut h, 0);
    assert!(!h.app.crypt.left.deleting && h.app.crypt_left_asking() && file.exists(), "Cancel deleted it");
    press(&mut h, 1);
    press(&mut h, 1);
    h.until(|a| !a.crypt_left_asking() && !file.exists() && !note.exists(), "deleted");
    assert!(dir.join(format!("{}.age", HIDDEN[0])).exists() && dir.join("a.png").exists() && h.app.notice.is_none());
    nothing_asked(&dir);
}

/// The file gone: the note too, without a window. Its disk not connected: no window, the note stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn gone_or_away_nothing_is_asked() {
    if own_folder("crypt_left::tests::gone_or_away_nothing_is_asked") {
        return;
    }
    let (dir, stick) = (folder("crypt-left-grid", &["a.png"]), folder("crypt-left-stick", &[]));
    let note = cut_short(&stick, &HIDDEN[..1], true);
    let away = stick.with_file_name("unplugged");
    std::fs::rename(&stick, &away).unwrap();
    nothing_asked(&dir);
    assert!(note.exists(), "forgotten with its disk away");
    std::fs::rename(&away, &stick).unwrap();
    std::fs::remove_file(stick.join(HIDDEN[0])).unwrap();
    nothing_asked(&dir);
    assert!(!note.exists(), "the note of a file gone stays");
}

/// Never over another window of the start (the tip of the day), nor over a picture: after them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn after_the_other_windows() {
    if own_folder("crypt_left::tests::after_the_other_windows") {
        return;
    }
    let dir = folder("crypt-left-tip", &["a.png"]);
    cut_short(&dir, &HIDDEN[..1], true);
    crate::crypt::tidy();
    let mut h = Harness::start(&dir.join("a.png").display().to_string());
    h.until(|a| a.viewing.is_some() && !a.crypt.left.waiting.is_empty(), "the picture");
    assert!(!h.app.asking(), "over the picture");
    h.key(egui::Key::Escape);
    h.until(|a| a.crypt_left_asking(), "the window at the grid");
    drop(h);
    crate::crypt::tidy();
    let mut h = Harness::start(&format!("{}/", dir.display()));
    h.app.tip_show(0);
    h.until(|a| !a.files().is_empty() && !a.crypt.left.waiting.is_empty(), "the grid under the tip");
    (0..5).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.tip.is_some() && !h.app.crypt_left_asking(), "over the tip");
    h.key(egui::Key::Escape);
    h.until(|a| a.tip.is_none() && a.crypt_left_asking(), "the window after the tip");
}

/// Those that may be the only copy left have a window of their own, after the others, that says so;
/// each window has the whole paths, in both languages, and one that could not be deleted is told.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_only_copy_is_told_apart() {
    if own_folder("crypt_left::tests::the_only_copy_is_told_apart") {
        return;
    }
    let (dir, other) = (folder("crypt-left-two", &["a.png"]), folder("crypt-left-alone", &[]));
    cut_short(&dir, &HIDDEN, true);
    let note = cut_short(&other, &HIDDEN[1..], false);
    let mut h = start(&dir);
    h.until(|a| a.crypt_left_asking(), "the window");
    let paths = |h: &Harness| h.app.crypt.left.windows[0].iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&h), HIDDEN.map(|n| dir.join(n)));
    let text = |h: &Harness, lang: &str| crate::save_dialogs::plain(&said(&I18n::new(lang), &h.app.crypt.left.windows[0]));
    for (lang, many, alone) in [("en", "They are still on the disk, not encrypted, under a hidden name:", "only cop"), ("it", "Sono ancora sul disco, non cifrati, con un nome nascosto:", "copi")] {
        let text = text(&h, lang);
        assert!(text.contains(many) && !text.contains(alone) && HIDDEN.iter().all(|n| text.contains(&dir.join(n).display().to_string())), "{text}");
        // They may be written over in part (audit 30/12 X30.2), said before where they are.
        let half = if lang == "en" { "They may already be partly overwritten: trust only the encrypted file." } else { "Possono essere già sovrascritti in parte: fidati solo del file cifrato." };
        assert!(text.find(half).is_some_and(|at| at < text.find(many).unwrap()), "{text}");
    }
    let one = &h.app.crypt.left.windows[0][..1];
    for (lang, half) in [("en", "It may already be partly overwritten: trust only the encrypted file."), ("it", "Può essere già sovrascritto in parte: fidati solo del file cifrato.")] {
        assert!(crate::save_dialogs::plain(&said(&I18n::new(lang), one)).contains(half), "{lang}");
    }
    // Their encrypted file goes while the window asks: not deleted, and said.
    std::fs::remove_file(dir.join(format!("{}.age", HIDDEN[0]))).unwrap();
    press(&mut h, 1);
    press(&mut h, 1);
    h.until(|a| a.notice.is_some(), "what was not deleted");
    assert_eq!(h.app.notice.as_ref().unwrap().title, title(&h.app.i18n, 2));
    let told = h.app.notice.as_ref().map(|n| (n.warning, crate::save_dialogs::plain(&n.text))).unwrap();
    // Not said untouched: the window had just said that they may be overwritten (audit 30/12 R16.3).
    assert!(told.0 && told.1.contains("2 originals not destroyed") && told.1.contains("the encrypted file is gone, or it changed") && !told.1.contains("untouched"), "{}", told.1);
    assert!(HIDDEN.iter().all(|n| dir.join(n).exists() && told.1.contains(&dir.join(n).display().to_string())), "{}", told.1);
    h.key(egui::Key::Escape);
    h.until(|a| a.crypt_left_asking(), "the window of the only copy");
    assert_eq!(paths(&h), [other.join(HIDDEN[1])]);
    for (lang, one, alone) in [("en", "It is still on the disk, not encrypted, under a hidden name:", "It may be the only copy left:"), ("it", "È ancora sul disco, non cifrato, con un nome nascosto:", "Potrebbe essere l'unica copia rimasta:")] {
        let text = text(&h, lang);
        assert!(text.contains(one) && text.contains(alone), "{text}");
        // It may be written over in part here too, with no encrypted file to trust (audit 30/12 R15.3).
        let half = if lang == "en" { "It may already be partly overwritten.\n" } else { "Può essere già sovrascritto in parte.\n" };
        assert!(text.find(half).is_some_and(|at| at < text.find(one).unwrap()), "{text}");
        assert!(!text.contains("trust only") && !text.contains("fidati"), "{text}");
        let asked = crate::save_dialogs::plain(&asked(&I18n::new(lang), &h.app.crypt.left.windows[0]));
        assert!(asked.contains(&alone.replace(':', ".")), "{asked}");
    }
    // As it opens in the smallest window, nothing scrolled: that it may be the only copy, whole, and in
    // the question before deleting too.
    let i18n = I18n::new("en");
    let whole = |text: &str| crate::save_dialogs::plain(text.split("\n\n").find(|p| p.contains("only copy")).unwrap());
    let (told, question) = (whole(&said(&i18n, &h.app.crypt.left.windows[0])), whole(&asked(&i18n, &h.app.crypt.left.windows[0])));
    (h.size, h.keep_painted) = (crate::frame::LEAST_WINDOW.into(), true);
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.visible(&told), "{told:?} not in sight: {:?}", h.painted);
    press(&mut h, 1);
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.crypt.left.deleting && h.visible(&question), "{question:?} not in sight: {:?}", h.painted);
    h.key(egui::Key::Escape);
    // Enter is Later here too.
    press(&mut h, 0);
    assert!(!h.app.crypt_left_asking() && other.join(HIDDEN[1]).exists() && note.exists());
    // Deleted all the same, when the user wants it.
    std::fs::remove_file(dir.join(HIDDEN[0])).unwrap();
    std::fs::remove_file(dir.join(HIDDEN[1])).unwrap();
    let mut h = start(&dir);
    h.until(|a| a.crypt_left_asking(), "the window of the only copy again");
    press(&mut h, 1);
    press(&mut h, 1);
    h.until(|_| !other.join(HIDDEN[1]).exists() && !note.exists(), "deleted");
}

/// The title says one or more.
#[test]
fn the_title_counts_them() {
    for (lang, one, more) in [("en", "Original not destroyed", "Originals not destroyed"), ("it", "Originale non distrutto", "Originali non distrutti")] {
        assert_eq!([1, 2, 12].map(|n| title(&I18n::new(lang), n)), [one, more, more]);
    }
}

/// A file of a few bytes is not one of "0 KB".
#[test]
fn a_small_file_has_its_bytes() {
    for (lang, one, few, more) in [("en", "1\u{a0}byte", "15\u{a0}bytes", "2\u{a0}KB"), ("it", "1\u{a0}byte", "15\u{a0}byte", "2\u{a0}KB")] {
        assert_eq!([1, 15, 2048].map(|n| crate::human::size(&I18n::new(lang), n)), [one, few, more]);
    }
}

/// Those whose turn had not come, under their own names: a window of their own, that says so in both
/// languages. Closed with the ✕, it is not an answer; Keep them, by Enter and by Esc, is asked once and
/// leaves the files; Delete for good… deletes them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_ones_not_reached_are_kept_or_deleted_once() {
    if own_folder("crypt_left::tests::the_ones_not_reached_are_kept_or_deleted_once") {
        return;
    }
    let dir = folder("crypt-left-own", &["a.png"]);
    let own = [dir.join("one.txt"), dir.join("two.txt")];
    for answer in ["enter", "esc", "delete"] {
        let note = not_reached(&dir, &own);
        drop({
            let mut h = start(&dir);
            h.until(|a| a.crypt_left_asking(), "the window");
            h
        });
        let mut h = start(&dir);
        h.until(|a| a.crypt_left_asking() && a.asking(), "the window again, not answered");
        for (lang, how, button) in [("en", "They are still on the disk, not encrypted, under their own names:", "Keep them"), ("it", "Sono ancora sul disco, non cifrati, col loro nome:", "Tienili")] {
            let i18n = I18n::new(lang);
            let text = crate::save_dialogs::plain(&said(&i18n, &h.app.crypt.left.windows[0]));
            assert!(text.contains(how) && own.iter().all(|p| text.contains(&p.display().to_string())), "{text}");
            assert!(!text.contains("overwritten") && !text.contains("sovrascritt"), "not touched yet: {text}");
            h.app.i18n = i18n;
            h.keep_painted = true;
            (0..3).for_each(|_| h.frame(Vec::new()));
            assert!(h.visible(button), "{button}: {:?}", h.painted);
        }
        match answer {
            "enter" => press(&mut h, 0),
            "esc" => h.key(egui::Key::Escape),
            _ => {
                press(&mut h, 1);
                assert!(h.app.crypt.left.deleting && own.iter().all(|p| p.exists()));
                press(&mut h, 1);
            }
        }
        h.until(|a| !a.crypt_left_asking() && !note.exists(), "the answer");
        assert!(own.iter().all(|p| p.exists() == (answer != "delete")), "{answer}");
        nothing_asked(&dir);
    }
}

/// One under a hidden name and one not reached: a window each, one at a time, that one first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn hidden_and_not_reached_one_at_a_time() {
    if own_folder("crypt_left::tests::hidden_and_not_reached_one_at_a_time") {
        return;
    }
    let (dir, other) = (folder("crypt-left-both", &["a.png"]), folder("crypt-left-both-own", &[]));
    let own = other.join("one.txt");
    let (note, kept) = (cut_short(&dir, &HIDDEN[..1], true), not_reached(&other, std::slice::from_ref(&own)));
    let mut h = start(&dir);
    h.until(|a| a.crypt_left_asking(), "the window");
    let paths = |h: &Harness| h.app.crypt.left.windows.iter().map(|w| w.iter().map(|f| f.path.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(paths(&h), [[dir.join(HIDDEN[0])], [own.clone()]]);
    h.key(egui::Key::Escape);
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.crypt_left_asking() && paths(&h) == [[own.clone()]]);
    press(&mut h, 0);
    h.until(|a| !a.crypt_left_asking() && !kept.exists(), "kept");
    assert!(note.exists() && own.exists() && dir.join(HIDDEN[0]).exists());
}

/// EyeCanSee closed over the window: with the ✕, and with its window not shown (minimized, then the
/// task bar's "Close window"), it closes at once, the file and its note left for the next start, as
/// by Later.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_over_the_window_shown_or_not() {
    use crate::window_close::hidden::tests::{pass_drawn, pass_not_drawn};
    if own_folder("crypt_left::tests::closed_over_the_window_shown_or_not") {
        return;
    }
    let dir = folder("crypt-left-closed", &["a.png"]);
    let note = cut_short(&dir, &HIDDEN[..1], true);
    let file = dir.join(HIDDEN[0]);
    for shown in [true, false] {
        let mut h = start(&dir);
        h.until(|a| a.crypt_left_asking() && a.asking(), "the window");
        let mut frame = eframe::Frame::_new_kittest();
        // A made-up time, later than any frame of the harness.
        let (commands, closes) = if shown { pass_drawn(&mut h, &mut frame, 1000.0, true) } else { pass_not_drawn(&mut h, &mut frame, 1000.0, true) };
        assert!(closes, "shown {shown}: EyeCanSee stayed open: {commands:?}");
        assert!(file.exists() && note.exists(), "shown {shown}: the file or its note gone");
    }
}
