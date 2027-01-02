//! A phone unplugged in the middle of a paste (P267; Piero, 26/12, with a true cable: 150 photos,
//! and each of those left was tried and listed with "The phone was disconnected." beside it). The
//! paste stops at the first file not read, and its window says why once, on top, then how many
//! arrived and how many did not. The same for a disk or a stick (D434). The phones are
//! `mtp::unplugged`'s, the disks folders pulled by `stick::pretend`; the names and the contents of the
//! files are made up.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use super::{Choice, Clip, Progress, run};
use crate::mtp::unplugged::{Plugged, pull};
use crate::mtp::{DISCONNECTED, Phone};
use crate::save_dialogs::plain;
use crate::source::{Error, Store, arrived::LATE};

const FIVE: [&str; 5] = ["DCIM/a.jpg", "DCIM/b.jpg", "DCIM/c.jpg", "DCIM/d.jpg", "DCIM/e.jpg"];

/// What is in the made-up file `path`: not the same in any two.
fn content(path: &str) -> Vec<u8> {
    format!("made up: {path};").repeat(9000).into_bytes()
}

fn phone(what: &str, files: &[&str]) -> Plugged {
    Plugged::new(what, &files.iter().map(|f| (*f, content(f))).collect::<Vec<_>>())
}

/// A folder of this computer, gone when dropped.
struct Pc(PathBuf);

impl Pc {
    fn new(what: &str) -> Pc {
        let root = std::env::temp_dir().join(format!("eyecansee-unplugged-pc-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Pc(root)
    }

    fn store(&self) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&self.0.to_string_lossy())).unwrap())
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every file below `dir`, hidden ones too, by its path there with "/".
fn below(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let name = e.file_name().into_string().unwrap();
        match e.path().is_dir() {
            true => found.extend(below(&e.path()).iter().map(|f| format!("{name}/{f}"))),
            false => found.push(name),
        }
    }
    found.sort();
    found
}

/// How a paste ended: the originals gone, the error, the progress.
type End = (Vec<String>, Result<(), Error>, Progress);

fn paste(from: (&Store, &str), paths: Vec<String>, cut: bool, to: (&Store, &str, &str)) -> End {
    paste_over(from, paths, cut, to, &HashMap::new())
}

/// `paste`, with what was chosen for the files already there.
fn paste_over(from: (&Store, &str), paths: Vec<String>, cut: bool, (to, base, dir): (&Store, &str, &str), choices: &HashMap<String, Choice>) -> End {
    let clip = Clip { op: from.0.clone(), base: from.1.into(), paths, cut, text: String::new() };
    let p = Progress::default();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (gone, r) = rt.block_on(run(&clip, to, base, dir, choices, &p));
    (gone, r, p)
}

/// `paths` of `phone` pasted into `pc`, the cable out as soon as `last` (its path there) arrived.
fn to_pc(phone: &Plugged, pc: &Pc, paths: &[&str], cut: bool, last: &str) -> End {
    let serial = phone.serial.clone();
    LATE.lock().unwrap().push((Path::new(&format!("{serial}/{last}")).join("arrived"), Box::new(move || pull(&serial))));
    taken(phone, pc, paths, cut)
}

/// `paths` of `phone` pasted into `pc`, in a folder named after the phone: `LATE` is one for all the
/// tests.
fn taken(phone: &Plugged, pc: &Pc, paths: &[&str], cut: bool) -> End {
    let dir = format!("{}/", phone.serial);
    std::fs::create_dir_all(pc.0.join(&dir)).unwrap();
    paste((&phone.store, &phone.base()), paths.iter().map(|f| phone.path(f)).collect(), cut, (&pc.store(), "test-pc://", &dir))
}

/// The window at the end, in Italian: its title and its text, without the names of the files that did not
/// arrive (`window_of`).
fn window(cut: bool, r: &Result<(), Error>, p: &Progress) -> (String, String) {
    window_of(cut, r, p, GONE)
}

/// `window`, whose first line, in bold, is `why`. With no file left out before the stop, every file that
/// did not arrive is named under their count, without a reason (CONTI3).
fn window_of(cut: bool, r: &Result<(), Error>, p: &Progress, why: &str) -> (String, String) {
    let i18n = crate::i18n::I18n::new("it");
    assert!(p.failed.lock().unwrap().is_empty(), "left out: {:?}", p.failed.lock().unwrap());
    let (title, text, copy, warning) = match crate::transfer_end::transfer_notice(&i18n, cut, ["/to/"; 2], r, p) {
        Some(n) => (n.title, n.text, n.copy.unwrap(), n.warning),
        None => {
            let part = crate::transfer_end::quiet_copy(&i18n, cut, ["/to/"; 2], r, p);
            (part.title, part.text, part.copy, part.warning)
        }
    };
    let top = crate::save_dialogs::headed(why);
    assert!(warning && text.starts_with(&format!("{top}\n\n")), "not on top, in bold: {text}");
    assert_eq!(copy.matches(why).count(), 1, "said again: {copy}");
    let missing = if p.inside_phone.load(Ordering::Relaxed) { 0 } else { p.files_total.load(Ordering::Relaxed) - p.files.load(Ordering::Relaxed) };
    let [said, seen] = [copy, plain(&text)].map(|text| {
        let (names, said): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("- "));
        assert!(names.len() == missing && !names.iter().any(|n| n.contains(": ")), "{missing} files: {text}");
        said.join("\n")
    });
    assert_eq!(said, seen);
    (title, said)
}

fn said(lines: &[&str]) -> String {
    lines.join("\n\n")
}

/// The files `there`, all of them and nothing else (no hidden one half written), as on the phone.
fn whole(pc: &Pc, phone: &Plugged, there: &[(&str, &str)]) {
    let dir = pc.0.join(&phone.serial);
    assert_eq!(below(&dir), there.iter().map(|(f, _)| *f).collect::<Vec<_>>());
    for (file, original) in there {
        assert!(std::fs::read(dir.join(file)).unwrap() == content(original), "{file} differs");
    }
}

const GONE: &str = "Il telefono è stato scollegato.";
const TWO: &str = "2 file su 5 copiati in /to/ prima dell'interruzione.";
const THREE: &str = "3 file non copiati: gli originali sono rimasti dov'erano.";
const NO_XMP: &str = "Di 1 foto manca il file .xmp: è rimasto dov'era.";
const OLD_XMP: &str = "Accanto a 1 foto c'è ancora il file .xmp di prima: quello nuovo non è arrivato.";
/// A photo and its sidecar.
const PAIR: [&str; 2] = ["DCIM/a.CR2", "DCIM/a.CR2.xmp"];
/// Of a move of the five, two of them only copied: the phone was gone before their originals went.
const MOVED: [&str; 4] = [GONE, "0 file su 5 spostati in /to/ prima dell'interruzione.", "2 file non spostati\nSono stati copiati, ma gli originali sono rimasti dov'erano.", "Altri 3 file non spostati: sono rimasti dov'erano."];

/// Five photos chosen, and their whole folder: two arrived whole, the third is asked of the phone,
/// and nothing after it.
#[test]
fn p267_a_copy_stops_at_the_first_file_not_read() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (what, paths, dir) in [("five", &FIVE[..], ""), ("folder", &["DCIM/"], "DCIM/")] {
        let (phone, pc) = (phone(what, &FIVE), Pc::new(what));
        // A whole folder goes in the order the disk lists it, not by name everywhere (tmpfs).
        let mut first: Vec<String> = match dir {
            "" => FIVE.iter().map(|f| crate::source::name(f).to_string()).collect(),
            _ => std::fs::read_dir(phone.file(dir)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(),
        };
        first.truncate(2);
        let last = format!("{dir}{}", first[1]);
        first.sort();
        let (gone, r, p) = to_pc(&phone, &pc, paths, false, &last);
        assert_eq!(r.as_ref().map_err(|e| e.0), Err(crate::mtp::DISCONNECTED), "{what}: {:?}", p.failed.lock().unwrap());
        assert_eq!((gone.len(), phone.asked().len()), (0, 1), "{what}: {:?}", phone.asked());
        let there = first.iter().map(|f| (format!("{dir}{f}"), format!("DCIM/{f}"))).collect::<Vec<_>>();
        whole(&pc, &phone, &there.iter().map(|(f, o)| (f.as_str(), o.as_str())).collect::<Vec<_>>());
        assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, TWO, THREE])), "{what}");
    }
}

/// The only file: nothing arrived.
#[test]
fn p267_a_file_alone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, pc) = (phone("alone", &["DCIM/a.jpg"]), Pc::new("alone"));
    phone.goes_when(|what, _| what == "download");
    let (_, r, p) = taken(&phone, &pc, &["DCIM/a.jpg"], false);
    whole(&pc, &phone, &[]);
    assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, "0 file su 1 copiati in /to/ prima dell'interruzione.", "1 file non copiato: l'originale è rimasto dov'era."])));
}

/// A move: no original goes that did not arrive whole; those that arrived could not be taken away
/// from the phone, and are counted apart (D350).
#[test]
fn p267_a_move_leaves_the_originals() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, pc) = (phone("move", &FIVE), Pc::new("move"));
    let (gone, r, p) = to_pc(&phone, &pc, &FIVE, true, "b.jpg");
    assert_eq!((gone.len(), below(&phone.file("DCIM")).len()), (0, 5));
    whole(&pc, &phone, &[("a.jpg", "DCIM/a.jpg"), ("b.jpg", "DCIM/b.jpg")]);
    assert_eq!(window(true, &r, &p), ("Spostamento interrotto".into(), said(&MOVED)));
}

/// As with Piero's cable, half way through a photo: a piece of it arrived already, and nothing of it
/// stays, under its name or a hidden one. Into this computer, copied and moved, and into another phone.
#[test]
fn p267_half_way_through_a_photo() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let half_way = |phone: &Plugged| {
        let mut pieces = 0;
        phone.goes_when(move |what, path| {
            pieces += usize::from(what == "next_chunk" && path.ends_with("c.jpg"));
            pieces == 2
        });
    };
    let at_a_piece = |phone: &Plugged| {
        let asked = phone.asked();
        assert!(asked[0].starts_with("next_chunk ") && !asked.iter().any(|a| a.contains("d.jpg") || a.contains("e.jpg")), "{asked:?}");
    };
    for cut in [false, true] {
        let what = if cut { "half-moved" } else { "half-copied" };
        let (phone, pc) = (phone(what, &FIVE), Pc::new(what));
        half_way(&phone);
        let (gone, r, p) = taken(&phone, &pc, &FIVE, cut);
        at_a_piece(&phone);
        assert_eq!((gone.len(), below(&phone.file("DCIM")).len()), (0, 5), "{what}: an original gone");
        whole(&pc, &phone, &[("a.jpg", "DCIM/a.jpg"), ("b.jpg", "DCIM/b.jpg")]);
        let wanted = if cut { ("Spostamento interrotto".into(), said(&MOVED)) } else { ("Copia interrotta".into(), said(&[GONE, TWO, THREE])) };
        assert_eq!(window(cut, &r, &p), wanted, "{what}");
    }

    let (from, to) = (phone("half-from", &FIVE), phone("half-to", &[]));
    std::fs::create_dir_all(to.file("DCIM")).unwrap();
    half_way(&from);
    let (_, r, p) = paste((&from.store, &from.base()), FIVE.map(|f| from.path(f)).to_vec(), false, (&to.store, &to.base(), &to.path("DCIM/")));
    at_a_piece(&from);
    assert_eq!(below(&to.file("DCIM")), ["a.jpg", "b.jpg"]);
    assert!(["a.jpg", "b.jpg"].iter().all(|f| std::fs::read(to.file("DCIM").join(f)).unwrap() == content(&format!("DCIM/{f}"))));
    assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, TWO, THREE])));
}

/// Inside the phone itself, which copies and moves by itself: the paste stops there too. The phone
/// may still end the file it was given, so the window does not say how many did not arrive.
#[test]
fn p267_inside_the_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (cut, call, title, done) in [
        (false, "copy", "Copia interrotta", "2 file su 5 copiati in /to/ prima dell'interruzione."),
        (true, "move-inside", "Spostamento interrotto", "2 file su 5 spostati in /to/ prima dell'interruzione."),
    ] {
        let phone = phone(call, &FIVE);
        std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
        phone.goes_when(move |what, path| what == call && path.ends_with("c.jpg"));
        let (_, r, p) = paste((&phone.store, &phone.base()), FIVE.map(|f| phone.path(f)).to_vec(), cut, (&phone.store, &phone.base(), &phone.path("Arrivo/")));
        assert_eq!(r.as_ref().map_err(|e| e.0), Err(crate::mtp::DISCONNECTED), "{call}: {:?}", p.failed.lock().unwrap());
        assert!(!phone.asked().iter().any(|a| a.contains("d.jpg") || a.contains("e.jpg")), "{call}: {:?}", phone.asked());
        assert_eq!(below(&phone.file("Arrivo")), ["a.jpg", "b.jpg"], "{call}");
        assert_eq!(window(cut, &r, &p), (title.into(), said(&[GONE, done])), "{call}");
        assert!(!cut || !copied(&phone), "tried as a copy too: {:?}", phone.asked());
    }
}

/// Whether the phone was asked to copy, once the cable was out: what a move it refuses becomes.
fn copied(phone: &Plugged) -> bool {
    phone.asked().iter().any(|a| ["copy ", "download ", "upload "].iter().any(|call| a.starts_with(call)))
}

/// A move inside the phone over a file already there, the cable out as that one steps aside: it stays,
/// and so does the original, which is not copied over it either (`renames::renamed_over`).
#[test]
fn p267_inside_the_phone_over_a_file() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = phone("over", &["DCIM/a.jpg", "DCIM/b.jpg", "DCIM/c.jpg", "Arrivo/b.jpg"]);
    phone.goes_when(|what, path| what == "rename" && path.ends_with("Arrivo/b.jpg"));
    let paths = ["DCIM/a.jpg", "DCIM/b.jpg", "DCIM/c.jpg"].map(|f| phone.path(f)).to_vec();
    let replace = HashMap::from([(phone.path("DCIM/b.jpg"), Choice::Replace)]);
    let (_, r, p) = paste_over((&phone.store, &phone.base()), paths, true, (&phone.store, &phone.base(), &phone.path("Arrivo/")), &replace);
    assert!(phone.asked().iter().any(|a| a.starts_with("rename ")), "the cable never went");
    assert!(!copied(&phone), "tried as a copy too: {:?}", phone.asked());
    assert_eq!((below(&phone.file("DCIM")), below(&phone.file("Arrivo"))), (vec!["b.jpg".to_string(), "c.jpg".into()], vec!["a.jpg".to_string(), "b.jpg".into()]));
    assert!(std::fs::read(phone.file("Arrivo/b.jpg")).unwrap() == content("Arrivo/b.jpg"), "the file there changed");
    assert_eq!(window(true, &r, &p), ("Spostamento interrotto".into(), said(&[GONE, "1 file su 3 spostati in /to/ prima dell'interruzione."])));
}

/// What the clipboard holds of `phone` once it was unplugged and seen gone (`App::on_devices`): the
/// session of the copy, used before, dead from now on.
fn gone_after_the_copy(phone: &Plugged) -> Store {
    let old = Store::Mtp(Phone::shared(&phone.serial));
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(old.list(&phone.path("DCIM/"))).unwrap();
    pull(&phone.serial);
    Phone::forget(&phone.serial);
    old
}

/// `gone_after_the_copy`, the phone plugged in again: a session of before does not come back to life.
fn back_after_the_copy(phone: &Plugged) -> Store {
    let old = gone_after_the_copy(phone);
    phone.plugged_again();
    let rt = tokio::runtime::Runtime::new().unwrap();
    assert_eq!(rt.block_on(old.list(&phone.path("DCIM/"))).map(|_| ()).map_err(|e| e.0), Err(DISCONNECTED), "the session of before answers");
    old
}

/// The names of the calls made to `phone` from now on.
fn calls(phone: &Plugged) -> Arc<Mutex<Vec<String>>> {
    let calls: Arc<Mutex<Vec<String>>> = Arc::default();
    let list = calls.clone();
    phone.goes_when(move |what, _| {
        list.lock().unwrap().push(what.to_string());
        false
    });
    calls
}

/// TELRIC: the phone unplugged and plugged in again between Ctrl+C or Ctrl+X and Ctrl+V. With the
/// session in use, as `App::paste` takes it, a paste inside the phone is made by the phone, as if it
/// had never gone: the files whole, the originals of a move gone, nothing else in the folders.
#[test]
fn telric_inside_the_phone_after_it_came_back() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for cut in [false, true] {
        let phone = phone(if cut { "back-moved" } else { "back-copied" }, &FIVE[..2]);
        std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
        let old = back_after_the_copy(&phone);
        let (from, grid, asked) = (old.in_use(), Store::Mtp(Phone::shared(&phone.serial)), calls(&phone));
        let (gone, r, p) = paste((&from, &phone.base()), FIVE[..2].iter().map(|f| phone.path(f)).collect(), cut, (&grid, &phone.base(), &phone.path("Arrivo/")));
        assert_eq!((&r, gone.len()), (&Ok(()), if cut { 2 } else { 0 }), "{:?}", p.failed.lock().unwrap());
        assert!(p.inside_phone.load(Ordering::Relaxed), "taken for two phones");
        assert_eq!(below(&phone.file("Arrivo")), ["a.jpg", "b.jpg"]);
        for f in &FIVE[..2] {
            assert!(std::fs::read(phone.file(&f.replace("DCIM", "Arrivo"))).unwrap() == content(f), "{f} differs");
            assert!(cut || std::fs::read(phone.file(f)).unwrap() == content(f), "{f}: the original changed");
        }
        assert_eq!(below(&phone.file("DCIM")).len(), if cut { 0 } else { 2 });
        let asked = asked.lock().unwrap();
        assert!(!asked.iter().any(|call| call == "download" || call == "upload"), "through the computer: {asked:?}");
    }
}

/// The same, moved to the computer: the files arrive whole, and only then their originals go.
#[test]
fn telric_moved_to_the_computer_after_it_came_back() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, pc) = (phone("back-to-pc", &FIVE), Pc::new("back-to-pc"));
    let from = back_after_the_copy(&phone).in_use();
    let dir = format!("{}/", phone.serial);
    std::fs::create_dir_all(pc.0.join(&dir)).unwrap();
    let (gone, r, p) = paste((&from, &phone.base()), FIVE.map(|f| phone.path(f)).to_vec(), true, (&pc.store(), "test-pc://", &dir));
    assert_eq!((&r, gone.len()), (&Ok(()), 5), "{:?}", p.failed.lock().unwrap());
    whole(&pc, &phone, &FIVE.map(|f| (&f[5..], f)));
    assert!(below(&phone.file("DCIM")).is_empty());
}

/// The same, moved inside the phone over a file already there: the original has its place, and the
/// one put aside for it is not left behind.
#[test]
fn telric_moved_over_a_file_after_it_came_back() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = phone("back-over", &["DCIM/b.jpg", "Arrivo/b.jpg"]);
    let from = back_after_the_copy(&phone).in_use();
    let (grid, replace) = (Store::Mtp(Phone::shared(&phone.serial)), HashMap::from([(phone.path("DCIM/b.jpg"), Choice::Replace)]));
    let (gone, r, p) = paste_over((&from, &phone.base()), vec![phone.path("DCIM/b.jpg")], true, (&grid, &phone.base(), &phone.path("Arrivo/")), &replace);
    assert_eq!((&r, gone.len()), (&Ok(()), 1), "{:?}", p.failed.lock().unwrap());
    assert_eq!(below(&phone.file("")), ["Arrivo/b.jpg"]);
    assert!(std::fs::read(phone.file("Arrivo/b.jpg")).unwrap() == content("DCIM/b.jpg"), "not the original");
}

/// The phone not back, alone or with another one in its place that has the same names: the paste stops,
/// said as ever, nothing goes and nothing is asked of the other one.
#[test]
fn telric_a_phone_not_back_stops_the_paste() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (what, replaced) in [("not-back", false), ("another", true)] {
        for cut in [false, true] {
            let what = format!("{what}-{cut}");
            let (gone_one, pc) = (phone(&what, &FIVE), Pc::new(&what));
            let from = gone_after_the_copy(&gone_one).in_use();
            let other = replaced.then(|| Plugged::new(&format!("{what}-other"), &FIVE.map(|f| (f, b"made up, of another phone".to_vec()))));
            let asked = other.as_ref().map(calls);
            let dir = format!("{}/", gone_one.serial);
            std::fs::create_dir_all(pc.0.join(&dir)).unwrap();
            let (gone, r, _) = paste((&from, &gone_one.base()), FIVE.map(|f| gone_one.path(f)).to_vec(), cut, (&pc.store(), "test-pc://", &dir));
            assert_eq!((r.map_err(|e| e.0), gone.len()), (Err(DISCONNECTED), 0), "{what}");
            whole(&pc, &gone_one, &[]);
            assert!(FIVE.iter().all(|f| std::fs::read(gone_one.file(f)).unwrap() == content(f)), "{what}: an original touched");
            if let (Some(other), Some(asked)) = (other, asked) {
                assert!(asked.lock().unwrap().is_empty(), "{what}: asked of another phone");
                assert!(FIVE.iter().all(|f| std::fs::read(other.file(f)).unwrap() == b"made up, of another phone"), "{what}: the other phone touched");
            }
        }
    }
}

/// Back and not opening (charging only): the move stops with the originals where they were, and the
/// reason is not that EyeCanSee tries again by itself.
#[cfg(all(feature = "print", feature = "pdf"))]
#[test]
fn telric_a_phone_back_that_does_not_open() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, pc) = (phone("back-shut", &FIVE), Pc::new("back-shut"));
    let from = gone_after_the_copy(&phone).in_use();
    phone.plugged_not_opening();
    let (gone, r, _) = paste((&from, &phone.base()), FIVE.map(|f| phone.path(f)).to_vec(), true, (&pc.store(), "test-pc://", ""));
    assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-not-ready-once"), 0));
    assert!(below(&pc.0).is_empty() && FIVE.iter().all(|f| std::fs::read(phone.file(f)).unwrap() == content(f)));
}

/// The defences under all of this, without the session in use: the phone taken for two, the original's
/// session dead. A move stops with the original where it was; over a file already there, that one has
/// its name and its content too.
#[test]
fn telric_a_dead_session_moves_nothing() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for over in [false, true] {
        let files = ["DCIM/b.jpg", "Arrivo/b.jpg"];
        let phone = phone(if over { "dead-over" } else { "dead" }, &files[..if over { 2 } else { 1 }]);
        std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
        let (old, grid) = (back_after_the_copy(&phone), Store::Mtp(Phone::shared(&phone.serial)));
        let choices = if over { HashMap::from([(phone.path("DCIM/b.jpg"), Choice::Replace)]) } else { HashMap::new() };
        let (gone, r, _) = paste_over((&old, &phone.base()), vec![phone.path("DCIM/b.jpg")], true, (&grid, &phone.base(), &phone.path("Arrivo/")), &choices);
        assert_eq!((r.map_err(|e| e.0), gone.len()), (Err(DISCONNECTED), 0), "over a file: {over}");
        assert!(std::fs::read(phone.file("DCIM/b.jpg")).unwrap() == content("DCIM/b.jpg"), "the original lost, over a file: {over}");
        assert_eq!(below(&phone.file("Arrivo")), if over { vec!["b.jpg"] } else { vec![] }, "over a file: {over}");
        assert!(!over || std::fs::read(phone.file("Arrivo/b.jpg")).unwrap() == content("Arrivo/b.jpg"), "the file there lost");
    }
}

/// Still plugged in and answering nothing more, as a file moves inside the phone or as the one already
/// there steps aside: the move stops there too, and the file is not tried as a copy, which would only
/// wait for the phone again.
#[test]
fn p267_a_silent_phone_is_not_asked_for_a_copy() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let three = ["DCIM/a.jpg", "DCIM/b.jpg", "DCIM/c.jpg"];
    for (name, call, at, there) in [("silent", "move-inside", "DCIM/b.jpg", "Arrivo/z.jpg"), ("silent-over", "rename", "Arrivo/b.jpg", "Arrivo/b.jpg")] {
        let phone = phone(name, &[&three[..], &[there]].concat());
        phone.says(|| mtp_rs::Error::NoAnswer);
        phone.goes_when(move |what, path| what == call && path.ends_with(at));
        let device = phone.stays_listed();
        let replace = HashMap::from([(phone.path("DCIM/b.jpg"), Choice::Replace)]);
        let (_, r, p) = paste_over((&phone.store, &phone.base()), three.map(|f| phone.path(f)).to_vec(), true, (&phone.store, &phone.base(), &phone.path("Arrivo/")), &replace);
        device.into_iter().for_each(mtp_rs::virtual_device::unregister_virtual_device);
        assert_eq!((r.map_err(|e| e.0), p.files.load(Ordering::Relaxed)), (Err("error-phone-timeout"), 1), "{name}: {:?}", phone.asked());
        assert!(!phone.asked().is_empty() && !copied(&phone) && !phone.asked().iter().any(|a| a.contains("c.jpg")), "{name}: {:?}", phone.asked());
        assert_eq!(below(&phone.file("DCIM")), ["b.jpg", "c.jpg"], "{name}");
        assert!(std::fs::read(phone.file(there)).unwrap() == content(there), "{name}: the file there changed");
    }
}

/// Photos moved inside the phone with their sidecar, the cable out between the first photo and its
/// own: that photo is there, and is one of those said moved.
#[test]
fn p267_a_photo_moved_without_its_sidecar() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = phone("sidecar-moved", &["DCIM/a.CR2", "DCIM/a.CR2.xmp", "DCIM/b.CR2", "DCIM/b.CR2.xmp"]);
    std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
    phone.goes_when(|what, path| what == "move-inside" && path.ends_with("a.CR2.xmp"));
    let paths = ["DCIM/a.CR2", "DCIM/b.CR2"].map(|f| phone.path(f)).to_vec();
    let (gone, r, p) = paste((&phone.store, &phone.base()), paths, true, (&phone.store, &phone.base(), &phone.path("Arrivo/")));
    assert_eq!((gone, below(&phone.file("Arrivo"))), (vec![phone.path("DCIM/a.CR2")], vec!["a.CR2".to_string()]));
    assert_eq!(below(&phone.file("DCIM")), ["a.CR2.xmp", "b.CR2", "b.CR2.xmp"]);
    assert_eq!(window(true, &r, &p), ("Spostamento interrotto".into(), said(&[GONE, "1 file su 2 spostati in /to/ prima dell'interruzione."])));
}

/// Photos with their sidecar: the cable goes between the first photo and its own, which is said missing
/// (XMPDET).
#[test]
fn p267_a_photo_with_its_sidecar() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let files = ["DCIM/a.CR2", "DCIM/a.CR2.xmp", "DCIM/b.CR2", "DCIM/b.CR2.xmp"];
    let (phone, pc) = (phone("sidecar", &files), Pc::new("sidecar"));
    let (_, r, p) = to_pc(&phone, &pc, &["DCIM/a.CR2", "DCIM/b.CR2"], false, "a.CR2");
    assert_eq!(phone.asked().len(), 1, "{:?}", phone.asked());
    whole(&pc, &phone, &[("a.CR2", "DCIM/a.CR2")]);
    assert_eq!(window(false, &r, &p).1, said(&[GONE, "1 file su 2 copiati in /to/ prima dell'interruzione.", NO_XMP, "1 file non copiato: l'originale è rimasto dov'era."]));
}

/// XMPDET, in a move, and in a folder, whose files are all counted, the sidecar too.
#[test]
fn xmpdet_a_photo_moved_or_in_a_folder() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let moved = [GONE, "0 file su 2 spostati in /to/ prima dell'interruzione.", "1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era.", NO_XMP, "Un altro file non spostato: è rimasto dov'era."];
    let folder = [GONE, "1 file su 2 copiati in /to/ prima dell'interruzione.", NO_XMP, "1 file non copiato: l'originale è rimasto dov'era."];
    let all = ["DCIM/a.CR2", "DCIM/a.CR2.xmp", "DCIM/b.CR2", "DCIM/b.CR2.xmp"];
    for (what, files, paths, cut, photo, wanted) in [("sidecar-cut", &all[..], &["DCIM/a.CR2", "DCIM/b.CR2"][..], true, "a.CR2", &moved[..]), ("sidecar-folder", &all[..2], &["DCIM/"], false, "DCIM/a.CR2", &folder)] {
        let (phone, pc) = (phone(what, files), Pc::new(what));
        let (gone, r, p) = to_pc(&phone, &pc, paths, cut, photo);
        assert_eq!((gone.len(), below(&phone.file("DCIM")).len()), (0, files.len()), "{what}");
        whole(&pc, &phone, &[(photo, "DCIM/a.CR2")]);
        assert_eq!(window(cut, &r, &p).1, said(wanted), "{what}");
    }
}

/// XMPDET: with an old sidecar already there, beside a photo pasted alone or in a folder that merges
/// into one there, that one stays and is said, and the phone gone is asked nothing for it.
#[test]
fn xmpdet_an_old_sidecar_there() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let alone = [GONE, "1 file su 1 copiati in /to/ prima dell'interruzione.", OLD_XMP];
    let folder = [GONE, "1 file su 2 copiati in /to/ prima dell'interruzione.", OLD_XMP, "1 file non copiato: l'originale è rimasto dov'era."];
    for (what, path, photo, wanted) in [("old", "DCIM/a.CR2", "a.CR2", &alone[..]), ("old-folder", "DCIM/", "DCIM/a.CR2", &folder)] {
        let (phone, pc) = (phone(what, &PAIR), Pc::new(what));
        let there = pc.0.join(&phone.serial).join(format!("{photo}.xmp"));
        std::fs::create_dir_all(there.parent().unwrap()).unwrap();
        std::fs::write(&there, "made up: old").unwrap();
        let (_, r, p) = to_pc(&phone, &pc, &[path], false, photo);
        assert_eq!(phone.asked().len(), 1, "{what}: {:?}", phone.asked());
        assert_eq!((below(&pc.0.join(&phone.serial)).len(), std::fs::read(&there).unwrap()), (2, b"made up: old".to_vec()), "{what}");
        assert_eq!(window(false, &r, &p).1, said(wanted), "{what}");
    }
}

/// XMPDET: the phone gone is the one written, in a copy, in a move, and with an old sidecar on it.
#[test]
fn xmpdet_to_a_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let copied = "1 file su 1 copiati in /to/ prima dell'interruzione.";
    let moved = ["0 file su 1 spostati in /to/ prima dell'interruzione.", "1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era."];
    for (what, cut, old, wanted) in [
        ("to-copied", false, &[][..], &[GONE, copied, NO_XMP][..]),
        ("to-moved", true, &[], &[GONE, moved[0], moved[1], NO_XMP]),
        ("to-old", false, &PAIR[1..], &[GONE, copied, OLD_XMP]),
    ] {
        let (to, pc) = (phone(what, old), Pc::new(what));
        std::fs::create_dir_all(to.file("DCIM")).unwrap();
        std::fs::create_dir_all(pc.0.join("DCIM")).unwrap();
        PAIR.iter().for_each(|f| std::fs::write(pc.0.join(f), format!("made up, new: {f}")).unwrap());
        to.goes_when(|what, path| what == "upload" && path.contains("a.CR2.xmp"));
        let (gone, r, p) = paste((&pc.store(), "test-pc://"), vec![PAIR[0].into()], cut, (&to.store, &to.base(), &to.path("DCIM/")));
        assert!(!to.asked().is_empty() && to.asked().iter().all(|a| a.starts_with("upload ")), "{what}: {:?}", to.asked());
        assert_eq!((gone.len(), below(&pc.0.join("DCIM")).len(), to.names("DCIM").len()), (0, 2, 1 + old.len()), "{what}");
        assert!(old.iter().all(|f| std::fs::read(to.file(f)).unwrap() == content(f)), "{what}: the old one changed");
        assert_eq!(window(cut, &r, &p).1, said(wanted), "{what}");
    }
}

/// A sidecar pasted over the old one of a phone, the cable out once the old one is deleted and before
/// the new one, whole under its hidden name, has its own (`Phone::put_in_place`): it takes it as the
/// folder is opened again (`Store::recover`).
#[test]
fn a_new_file_left_hidden_on_a_phone_takes_its_name() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (to, pc) = (phone("hidden-new", &PAIR[1..]), Pc::new("hidden-new"));
    std::fs::create_dir_all(pc.0.join("DCIM")).unwrap();
    PAIR.iter().for_each(|f| std::fs::write(pc.0.join(f), format!("made up, new: {f}")).unwrap());
    let mut deleted = false;
    to.goes_when(move |what, path| {
        deleted |= what == "delete" && path.ends_with("/a.CR2.xmp");
        deleted && what == "rename"
    });
    let (_, r, _) = paste((&pc.store(), "test-pc://"), vec![PAIR[0].into()], false, (&to.store, &to.base(), &to.path("DCIM/")));
    assert_eq!(r.map_err(|e| e.0), Err(crate::mtp::DISCONNECTED));
    assert_eq!(below(&to.file("DCIM")), [".a.CR2.xmp.eyecansee-new", "a.CR2"]);
    let again = to.plugged_again();
    tokio::runtime::Runtime::new().unwrap().block_on(again.list(&to.path("DCIM/"))).unwrap();
    assert_eq!(below(&to.file("DCIM")), ["a.CR2", "a.CR2.xmp"]);
    assert_eq!(std::fs::read_to_string(to.file(PAIR[1])).unwrap(), format!("made up, new: {}", PAIR[1]));
}

/// XMPDET: a phone still plugged in that answers nothing more leaves the photo without its sidecar too.
#[test]
fn xmpdet_a_silent_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, pc) = (phone("sidecar-silent", &PAIR), Pc::new("sidecar-silent"));
    phone.says(|| mtp_rs::Error::NoAnswer);
    let device = phone.stays_listed();
    let (_, r, p) = to_pc(&phone, &pc, &PAIR[..1], false, "a.CR2");
    device.into_iter().for_each(mtp_rs::virtual_device::unregister_virtual_device);
    assert_eq!(r.as_ref().map_err(|e| e.0), Err("error-phone-timeout"));
    whole(&pc, &phone, &[("a.CR2", "DCIM/a.CR2")]);
    let copy = crate::transfer_end::quiet_copy(&crate::i18n::I18n::new("it"), false, ["/to/"; 2], &r, &p).copy;
    assert!(copy.ends_with(&format!("\n\n{NO_XMP}")), "{copy}");
}

/// XMPDET: copied inside the phone, which may still end the sidecar it was given: nothing is said of
/// it. Moved there, `p267_a_photo_moved_without_its_sidecar`.
#[test]
fn xmpdet_inside_the_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = phone("sidecar-inside", &PAIR);
    std::fs::create_dir_all(phone.file("Arrivo")).unwrap();
    phone.goes_when(|what, path| what == "copy" && path.ends_with("a.CR2.xmp"));
    let (_, r, p) = paste((&phone.store, &phone.base()), vec![phone.path(PAIR[0])], false, (&phone.store, &phone.base(), &phone.path("Arrivo/")));
    assert_eq!(below(&phone.file("Arrivo")), ["a.CR2"]);
    assert_eq!(window(false, &r, &p).1, said(&[GONE, "1 file su 1 copiati in /to/ prima dell'interruzione."]));
}

/// To another phone, the one read unplugged; and from the computer, the one written.
#[test]
fn p267_to_a_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let to = phone("to", &[]);
    let from = phone("from", &FIVE);
    from.goes_when(|what, path| what == "download" && path.ends_with("c.jpg"));
    std::fs::create_dir_all(to.file("DCIM")).unwrap();
    let dir = to.path("DCIM/");
    let (_, r, p) = paste((&from.store, &from.base()), FIVE.map(|f| from.path(f)).to_vec(), false, (&to.store, &to.base(), &dir));
    assert_eq!((from.asked().len(), below(&to.file("DCIM"))), (1, vec!["a.jpg".to_string(), "b.jpg".into()]), "{:?}", from.asked());
    assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, TWO, THREE])));

    let (to, pc) = (phone("written", &[]), Pc::new("written"));
    std::fs::create_dir_all(to.file("DCIM")).unwrap();
    std::fs::create_dir_all(pc.0.join("DCIM")).unwrap();
    FIVE.iter().for_each(|f| std::fs::write(pc.0.join(f), content(f)).unwrap());
    to.goes_when(|what, path| what == "upload" && path.ends_with("c.jpg"));
    let (_, r, p) = paste((&pc.store(), "test-pc://"), FIVE.map(String::from).to_vec(), false, (&to.store, &to.base(), &dir));
    assert_eq!(to.names("DCIM"), ["a.jpg", "b.jpg"]);
    assert!(to.names("DCIM").iter().all(|f| std::fs::read(to.file("DCIM").join(f)).unwrap() == content(&format!("DCIM/{f}"))));
    assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, TWO, THREE])));
}

/// Windows can say an unplugged phone with an error not among those known (WPD's, made up here):
/// the phone no longer among the devices, it is the same end. Still there, that error is of the file
/// alone, left out, and the copy goes on.
#[test]
fn p267_an_error_not_known() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let unknown = || mtp_rs::Error::Other { detail: "HRESULT 0x80004005: made up".into() };
    let (gone, pc) = (phone("unknown", &FIVE), Pc::new("unknown"));
    gone.says(unknown);
    let (_, r, p) = to_pc(&gone, &pc, &FIVE, false, "b.jpg");
    assert_eq!(gone.asked().len(), 1, "{:?}", gone.asked());
    assert_eq!(window(false, &r, &p), ("Copia interrotta".into(), said(&[GONE, TWO, THREE])));

    let (there, pc) = (phone("listed", &FIVE), Pc::new("listed"));
    there.says(unknown);
    let device = there.stays_listed();
    let (_, r, p) = to_pc(&there, &pc, &FIVE, false, "b.jpg");
    device.into_iter().for_each(mtp_rs::virtual_device::unregister_virtual_device);
    assert_eq!((r, p.failed.lock().unwrap().len(), p.files.load(Ordering::Relaxed)), (Ok(()), 3, 2));
}

/// A server that does not give one file, its folder still there: that file is left out and named, the
/// others arrive. A guard: it was so before P267 too, and whether the server is there is still asked of
/// the folder, never told by the error (`mtp::stops`).
#[test]
fn p267_a_server_goes_on() {
    use crate::audit_family_1::fake_ftp;
    let mut tree = fake_ftp::Tree::default();
    tree.folder("/album", &[("a.jpg", b"made up a"), ("b.jpg", b"made up b"), ("c.jpg", b"made up c")]);
    tree.files.remove("/album/b.jpg");
    let (target, tree) = fake_ftp::start(tree);
    let pc = Pc::new("server");
    let from = Store::Ftp(crate::ftp::Server::shared(target));
    // The folder, so the sizes come from its listing, which has "b.jpg": refused only once read.
    let (_, r, p) = paste((&from, "ftp://test/"), vec!["album/".into()], false, (&pc.store(), "test-pc://", ""));
    let failed: Vec<String> = p.failed.lock().unwrap().iter().map(|(f, _)| f.clone()).collect();
    assert_eq!((&r, failed, below(&pc.0)), (&Ok(()), vec!["album/b.jpg".to_string()], vec!["album/a.jpg".to_string(), "album/c.jpg".into()]));
    let log = tree.lock().unwrap().log.clone();
    let read = |file: &str| log.iter().position(|l| l.starts_with("RETR") && l.ends_with(file)).unwrap_or_else(|| panic!("{file}: {log:?}"));
    assert!(log[read("b.jpg")..read("c.jpg")].iter().any(|l| l.starts_with("CWD") && l.trim_end_matches('/').ends_with("album")), "{log:?}");
    let n = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("it"), false, ["/to/"; 2], &r, &p).unwrap();
    assert!(n.title == "Copiato in parte" && !n.text.contains("scollegato"), "{}: {}", n.title, n.text);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    for (id, detail) in [(crate::source::SILENT, "x"), (crate::source::NETWORK_UNREACHED, ""), ("error-detail", "connection reset"), ("error-no-device", ""), ("batch-failed", "a.mp4: batch-failed-other\u{1}"), (crate::mtp::DISCONNECTED, "x")] {
        assert_eq!(rt.block_on(crate::mtp::stops(&[&from, &pc.store()], &(id, detail.into()))), None, "{id}: no phone here");
    }
}

const DISK: &str = "Il disco è stato scollegato.";

/// `FIVE` pasted (`cut`: moved) from the folder "from-<what>" to "to-<what>", the disk of the folder
/// `out` of the two pulled out once the file `last` arrived.
fn disk_out(what: &str, cut: bool, (out, last): (&str, &str)) -> (Pc, End) {
    let (pc, from, to) = (Pc::new(&format!("disk-{what}")), format!("from-{what}/"), format!("to-{what}/"));
    std::fs::create_dir_all(pc.0.join(&from).join("DCIM")).unwrap();
    std::fs::create_dir_all(pc.0.join(&to)).unwrap();
    FIVE.iter().for_each(|f| std::fs::write(pc.0.join(&from).join(f), content(f)).unwrap());
    let disk = pc.0.canonicalize().unwrap().join(format!("{out}-{what}"));
    LATE.lock().unwrap().push((Path::new(&format!("{to}{last}")).join("arrived"), Box::new(move || crate::stick::pretend::pull(&disk))));
    let store = pc.store();
    // Two places, or a move would be a rename.
    let end = paste((&store, "test-from://"), FIVE.iter().map(|f| format!("{from}{f}")).collect(), cut, (&store, "test-to://", &to));
    (pc, end)
}

/// The files in the folder `dir`, each whole.
fn whole_in(dir: &Path, files: &[&str]) {
    assert_eq!(below(dir), files);
    files.iter().for_each(|f| assert!(std::fs::read(dir.join(f)).unwrap() == content(&format!("DCIM/{f}")), "{f} differs"));
}

/// D434: the stick a paste goes to, unplugged once two of five files are there. It stops at the third,
/// with the window of a phone, and the two are whole on the stick. In a move (one file there: its
/// original may go once a second has passed) every original is where it was.
#[test]
fn d434_to_a_disk() {
    let (pc, (_, r, p)) = disk_out("copy", false, ("to", "b.jpg"));
    whole_in(&pc.0.join("to-copy.away"), &["a.jpg", "b.jpg"]);
    assert_eq!(window_of(false, &r, &p, DISK), ("Copia interrotta".into(), said(&[DISK, TWO, THREE])));

    let (pc, (gone, r, p)) = disk_out("move", true, ("to", "a.jpg"));
    whole_in(&pc.0.join("from-move/DCIM"), &FIVE.map(|f| &f[5..]));
    assert!(gone.is_empty(), "{gone:?}");
    let moved = [DISK, MOVED[1], "1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era.", "Altri 4 file non spostati: sono rimasti dov'erano."];
    assert_eq!(window_of(true, &r, &p, DISK), ("Spostamento interrotto".into(), said(&moved)));
}

/// The disk a paste is read from: the same.
#[test]
fn d434_from_a_disk() {
    let (pc, (_, r, p)) = disk_out("read", false, ("from", "b.jpg"));
    whole_in(&pc.0.join("to-read"), &["a.jpg", "b.jpg"]);
    assert_eq!(window_of(false, &r, &p, DISK), ("Copia interrotta".into(), said(&[DISK, TWO, THREE])));
}

/// The window at the end of a paste of `FIVE` from "from-<what>" that did not bring them all: its text, as
/// a list of lines, and what its Copy takes, each name without the folder it is in.
#[cfg(unix)]
fn named_in(what: &str, cut: bool, r: &Result<(), Error>, p: &Progress) -> [Vec<String>; 2] {
    let n = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("it"), cut, ["/to/"; 2], r, p).expect("a window with the names");
    let lines = |text: String| text.replace(&format!("from-{what}/DCIM/"), "").lines().filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>();
    [lines(plain(&n.text)), lines(n.copy.unwrap())]
}

/// CONTI3: every file that did not arrive is named under the one count, first the one left out before
/// the stop, with why, then the one it stopped at and those never begun. The stick of arrival pulled
/// out, one file not read before; and with none. Copied and moved.
#[test]
#[cfg(unix)]
fn conti3_every_file_not_copied_is_named() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let (pc, (_, r, p)) = disk_out("named", false, ("to", "b.jpg"));
    drop(pc);
    for lines in named_in("named", false, &r, &p) {
        assert_eq!(lines, [DISK, TWO, THREE, "- c.jpg", "- d.jpg", "- e.jpg"]);
    }
    for (what, cut, top, count) in [
        ("unread", false, vec![DISK, "1 file su 5 copiati in /to/ prima dell'interruzione."], "4 file non copiati: gli originali sono rimasti dov'erano."),
        ("unread-cut", true, vec![DISK, MOVED[1], "1 file non spostato", "È stato copiato, ma l'originale è rimasto dov'era."], "Altri 4 file non spostati: sono rimasti dov'erano."),
    ] {
        let (pc, from, to) = (Pc::new(what), format!("from-{what}/"), format!("to-{what}/"));
        std::fs::create_dir_all(pc.0.join(&from).join("DCIM")).unwrap();
        std::fs::create_dir_all(pc.0.join(&to)).unwrap();
        FIVE.iter().for_each(|f| std::fs::write(pc.0.join(&from).join(f), content(f)).unwrap());
        std::fs::set_permissions(pc.0.join(&from).join("DCIM/a.jpg"), std::fs::Permissions::from_mode(0o000)).unwrap();
        let disk = pc.0.canonicalize().unwrap().join(format!("to-{what}"));
        LATE.lock().unwrap().push((Path::new(&format!("{to}b.jpg")).join("arrived"), Box::new(move || crate::stick::pretend::pull(&disk))));
        let store = pc.store();
        let (_, r, p) = paste((&store, "test-from://"), FIVE.iter().map(|f| format!("{from}{f}")).collect(), cut, (&store, "test-to://", &to));
        for lines in named_in(what, cut, &r, &p) {
            let (said, names) = lines.split_at(top.len());
            assert_eq!((said, &names[0]), (&top.iter().map(|l| l.to_string()).collect::<Vec<_>>()[..], &count.to_string()), "{lines:?}");
            assert!(names[1].starts_with("- a.jpg: ") && names[2..] == ["- c.jpg", "- d.jpg", "- e.jpg"], "{lines:?}");
        }
    }
}

/// CONTI3: stopped by an error that is not of a phone or a disk gone (here the folder of arrival no
/// longer takes files, as a server that refuses), the window says too how many did not arrive, and
/// which: with those that did they are all.
#[test]
#[cfg(unix)]
fn conti3_another_error_has_the_count_too() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let (pc, from, to) = (Pc::new("refused"), "from-refused/", "to-refused/");
    std::fs::create_dir_all(pc.0.join(from).join("DCIM")).unwrap();
    std::fs::create_dir_all(pc.0.join(to)).unwrap();
    FIVE.iter().for_each(|f| std::fs::write(pc.0.join(from).join(f), content(f)).unwrap());
    let there = pc.0.join(to);
    let mode = |dir: &Path, mode| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    let locked = there.clone();
    LATE.lock().unwrap().push((Path::new(&format!("{to}b.jpg")).join("arrived"), Box::new(move || mode(&locked, 0o555))));
    let store = pc.store();
    let (_, r, p) = paste((&store, "test-from://"), FIVE.iter().map(|f| format!("{from}{f}")).collect(), false, (&store, "test-to://", to));
    mode(&there, 0o755);
    whole_in(&there, &["a.jpg", "b.jpg"]);
    for lines in named_in("refused", false, &r, &p) {
        assert_eq!(lines[0], TWO, "{lines:?}");
        assert_eq!(lines[lines.len() - 4..], [THREE, "- c.jpg", "- d.jpg", "- e.jpg"], "{lines:?}");
    }
}

/// One file alone: its name in the sentence, as before D434; and a file gone from a disk that is there
/// is still that.
#[test]
fn d434_one_file() {
    let pc = Pc::new("disk-one");
    std::fs::create_dir_all(pc.0.join("disk")).unwrap();
    let one = || paste((&pc.store(), "test-pc://"), vec!["disk/a.jpg".into()], false, (&pc.store(), "test-pc://", "")).1.unwrap_err();
    let said = |(id, detail): Error| ["en", "it"].map(|lang| crate::i18n::I18n::new(lang).error(id, &detail));
    let there = said(one());
    assert!(!there[0].contains("disconnected") && !there[1].contains("scollegato"), "{there:?}");
    crate::stick::pretend::pull(&pc.0.canonicalize().unwrap().join("disk"));
    assert_eq!(said(one()), ["\"a.jpg\": the disk was disconnected.", "\"a.jpg\": il disco è stato scollegato."]);
}
