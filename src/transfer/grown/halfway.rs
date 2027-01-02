//! A move between two places that stops half way through a folder (25/12): what it had copied of it
//! was said moved, with the originals all there, as they go only once the whole folder is copied.
//! Each count is told against the originals looked for on the disk. gvfs made of folders of this
//! computer, the server a made-up name.

use super::*;
use crate::file_undo::{Last, Report, Undoing, seal, undo};
use crate::source::Deletion;
use crate::source::arrived::{LATE, NOT_WHOLE};

const GVFS: &str = "gvfs/ftp:host=made-up.example";
/// A photo, then a folder of folders: the move stops at `f/b/2.mp4`, or later in `f/b/`.
const FILES: [&str; 7] = ["x.jpg", "f/a/0.jpg", "f/a/1.jpg", "f/b/2.mp4", "f/b/3.jpg", "f/b/4.jpg", "f/b/5.jpg"];
const PASTED: [&str; 2] = ["x.jpg", "f/"];

/// The files as they are made: the video large enough to be held half way.
fn content(name: &str) -> Vec<u8> {
    if name.ends_with(".mp4") { vec![7; BIG] } else { format!("made up {name}").into_bytes() }
}

fn made(what: &str) -> Folders {
    let d = Folders::new(&format!("halfway-{what}"));
    for dir in ["from/f/a", "from/f/b"] {
        std::fs::create_dir_all(d.0.join(dir)).unwrap();
    }
    FILES.iter().for_each(|f| d.write(&format!("from/{f}"), &content(f)));
    d
}

/// Of `files`, those whose original is no longer there.
fn went(d: &Folders, files: &[&str]) -> usize {
    files.iter().filter(|f| d.read(&format!("from/{f}")).is_none()).count()
}

/// A move of `PASTED` stopped while it copies the video, the files before it there: by Cancel, or
/// (`taken`) by a file another program makes under the video's name.
fn stopped_at_the_video(d: &Folders, taken: bool) -> Done {
    let there = d.0.join("to/f/b");
    let begun = |p: &Progress| {
        let half = p.files.load(Ordering::Relaxed) == 3 && there.is_dir();
        if half && !taken {
            p.cancel.store(true, Ordering::Relaxed);
        }
        half
    };
    let then = || {
        if taken {
            d.write("to/f/b/2.mp4", b"another's");
        }
    };
    let replaced = crate::replaced::Replaced::Into(Deletion::TrashFolder);
    let done = rt().block_on(pasted_as(d.store("from"), &d.store("to"), (&PASTED, true, replaced), begun, then));
    assert_eq!(done.1.as_ref().unwrap_err().0, if taken { "error-exists" } else { "error-cancelled" });
    done
}

/// The files said moved at the end of the move are those whose originals went, no more; the others
/// that arrived are counted as only copied.
fn told_right(d: &Folders, files: &[&str], (gone, r, p): &Done) {
    let went = went(d, files);
    for (lang, said) in [("en", format!("{went} of {} files moved", files.len())), ("it", format!("{went} file su {} spostati", files.len()))] {
        let part = crate::transfer_end::quiet_copy(&crate::i18n::I18n::new(lang), true, ["Made-up", "/made-up/"], r, p);
        println!("== {lang}: {}\n{}", part.title, part.copy);
        assert!(part.copy.starts_with(&said), "{went} originals went ({gone:?}), said: {}", part.copy);
    }
    assert_eq!(p.kept.load(Ordering::Relaxed), p.files.load(Ordering::Relaxed) - went, "copied only");
}

#[test]
fn half_moved_stopped_by_an_error_says_what_went() {
    let d = made("error");
    let done = stopped_at_the_video(&d, true);
    assert_eq!(went(&d, &FILES), 1, "only the photo before the folder");
    told_right(&d, &FILES, &done);
}

#[test]
fn half_moved_cancelled_says_what_went() {
    let d = made("cancel");
    let done = stopped_at_the_video(&d, false);
    assert_eq!(went(&d, &FILES), 1, "only the photo before the folder");
    told_right(&d, &FILES, &done);
}

#[test]
fn half_moved_stopped_at_the_third_says_what_went() {
    let d = made("third");
    let to = format!("to/{GVFS}");
    std::fs::create_dir_all(d.0.join(&to)).unwrap();
    for f in ["f/b/3.jpg", "f/b/4.jpg", "f/b/5.jpg"] {
        let file = d.0.join(&to).join(f);
        let cut = file.clone();
        LATE.lock().unwrap().push((file, Box::new(move || std::fs::OpenOptions::new().write(true).open(cut).unwrap().set_len(2).unwrap())));
    }
    let done = rt().block_on(pasted(d.store("from"), &d.store(&to), &PASTED, true, listed, || {}));
    assert_eq!((&done.1, went(&d, &FILES)), (&Err((NOT_WHOLE, "5.jpg".to_string())), 1));
    told_right(&d, &FILES, &done);
}

/// A photo copied whole whose `.xmp` stops the move, its name taken meanwhile: both stay. (Cancel waits
/// for the `.xmp`: `dates::tests::couples`.)
#[test]
fn half_moved_a_photo_stopped_at_its_xmp_says_what_went() {
    let d = made("xmp");
    d.write("from/y.jpg", b"made up y");
    d.write("from/y.jpg.xmp", &vec![7; BIG]);
    let begun = |p: &Progress| p.files.load(Ordering::Relaxed) == 2;
    let done = rt().block_on(pasted(d.store("from"), &d.store("to"), &["x.jpg", "y.jpg"], true, begun, || d.write("to/y.jpg.xmp", b"another's")));
    let files = ["x.jpg", "y.jpg"];
    assert_eq!(done.1.as_ref().unwrap_err().0, "error-exists");
    assert_eq!((went(&d, &files), d.read("from/y.jpg.xmp").is_some()), (1, true));
    told_right(&d, &files, &done);
}

/// D350: under what moved, how many files were only copied; with what is left, all the lines add up
/// to the files of the move, looked for on the disk. Stopped by an error: 1 moved, 2 only copied, 4
/// never there. At the third not whole: 1, 2, the three named, and 1 never tried (D347). Cancelled:
/// no window, as before.
#[test]
fn half_moved_the_lines_of_the_message_add_up() {
    let error = made("lines-error");
    let stopped = stopped_at_the_video(&error, true);
    let third = made("lines-third");
    let to = format!("to/{GVFS}");
    std::fs::create_dir_all(third.0.join(&to)).unwrap();
    for f in ["f/b/2.mp4", "f/b/3.jpg", "f/b/4.jpg"] {
        let file = third.0.join(&to).join(f);
        let cut = file.clone();
        LATE.lock().unwrap().push((file, Box::new(move || std::fs::OpenOptions::new().write(true).open(cut).unwrap().set_len(2).unwrap())));
    }
    let at_third = rt().block_on(pasted(third.store("from"), &third.store(&to), &PASTED, true, listed, || {}));
    for (d, to, (_, r, p), named, untried) in [(&error, "to", &stopped, 0, 4), (&third, to.as_str(), &at_third, 3, 1)] {
        let copied = FILES.iter().filter(|f| d.read(&format!("from/{f}")).is_some() && d.read(&format!("{to}/{f}")) == Some(content(f))).count();
        assert_eq!((went(d, &FILES), copied, not_read(p).len(), untried), (1, 2, named, FILES.len() - 1 - 2 - named));
        for (lang, top, only_copied, list) in [
            ("en", "1 of 7 files moved to /made-up/ before it stopped.", "2 files not moved\nThey were copied, but the originals stayed where they were.", ["3 items not copied\n", "one more file was not moved."]),
            ("it", "1 file su 7 spostati in /made-up/ prima dell'interruzione.", "2 file non spostati\nSono stati copiati, ma gli originali sono rimasti dov'erano.", ["3 elementi non copiati\n", "un altro file non è stato spostato."]),
        ] {
            let i18n = crate::i18n::I18n::new(lang);
            let notice = crate::transfer_end::transfer_notice(&i18n, true, ["Made-up", "/made-up/"], r, p);
            let text = notice.unwrap().copy.unwrap();
            println!("== {lang}\n{text}");
            // Under one count with their names, all of them (CONTI3).
            let rest = i18n.t_args("transfer-others-not-moved-after-error", &[("n", "4")]);
            assert_eq!(text.split_once(&format!("\n\n{rest}\n- ")).map(|(_, names)| names.lines().count()), (named == 0).then_some(4), "{text}");
            assert!(text.starts_with(&format!("{top}\n\n{only_copied}\n\n")), "{text}");
            assert_eq!(text.matches(only_copied).count(), 1, "{text}");
            assert_eq!(list.map(|l| text.contains(l)), [named > 0; 2], "{text}");
        }
    }
    let d = made("lines-cancel");
    let (_, r, p) = stopped_at_the_video(&d, false);
    let i18n = crate::i18n::I18n::new("en");
    assert!(crate::transfer_end::transfer_notice(&i18n, true, ["Made-up", "/made-up/"], &r, &p).is_none());
    assert_eq!(crate::transfer_end::quiet_copy(&i18n, true, ["Made-up", "/made-up/"], &r, &p).copy, "1 of 7 files moved to /made-up/ before you cancelled.");
}

/// Every file once, whole: its original or, only if that went, its copy in `to`.
fn all_there(d: &Folders, at: &str) {
    for f in FILES {
        assert!(d.read(&format!("{at}/{f}")) == Some(content(f)), "{at}/{f}");
    }
}

/// The move stopped, then asked again, merging into what the first left: all there once, no second
/// folder, nothing left behind.
#[test]
fn half_moved_then_moved_again_loses_and_doubles_nothing() {
    let d = made("again");
    let _ = stopped_at_the_video(&d, false);
    assert_eq!(d.names("to"), ["f", "x.jpg"]);
    let replaced = crate::replaced::Replaced::Deleted;
    let (gone, r, p) = rt().block_on(pasted_as(d.store("from"), &d.store("to"), (&["f/"], true, replaced), listed, || {}));
    assert_eq!((gone, r), (vec!["f/".to_string()], Ok(())));
    all_there(&d, "to");
    assert_eq!((d.names("to"), d.names("to/f"), d.names("to/f/a"), d.names("to/f/b").len()), (vec!["f".into(), "x.jpg".into()], vec!["a".into(), "b".into()], vec!["0.jpg".into(), "1.jpg".into()], 4));
    assert_eq!((d.names("from").len(), p.kept.load(Ordering::Relaxed)), (0, 0));
}

/// The same into a folder opened through gvfs, where nothing is replaced nor merged: the folder goes
/// whole beside what the first move had copied of it, which stays; nothing is lost.
#[test]
fn half_moved_then_moved_again_into_gvfs_goes_beside() {
    let d = made("again-gvfs");
    let to = format!("to/{GVFS}");
    let mount = d.0.join(&to);
    std::fs::create_dir_all(&mount).unwrap();
    let begun = |p: &Progress| {
        let half = p.files.load(Ordering::Relaxed) == 3;
        p.cancel.store(half, Ordering::Relaxed);
        half
    };
    let first = rt().block_on(pasted(d.store("from"), &d.store(&to), &PASTED, true, begun, || {}));
    told_right(&d, &FILES, &first);
    let (gone, r, _) = rt().block_on(pasted(d.store("from"), &d.store(&to), &["f/"], true, listed, || {}));
    assert_eq!((gone, r, d.names(&to)), (vec!["f/".to_string()], Ok(()), vec!["f".into(), "f (2)".into(), "x.jpg".into()]));
    for f in &FILES[1..] {
        assert!(d.read(&format!("{to}/{}", f.replacen("f/", "f (2)/", 1))) == Some(content(f)), "{f}");
    }
    assert_eq!(d.names(&format!("{to}/f/a")), ["0.jpg", "1.jpg"], "copied by the first");
}

/// The undo of the move of `paths` that ended with `p`, the copies deleted.
fn undone(d: &Folders, paths: &[&str], p: &Progress) -> Report {
    let clip = Clip { op: d.store("from"), base: "test-spg-a://".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut: true, text: String::new() };
    rt().block_on(async {
        seal(&clip, &d.store("to"), "test-spg-b://", p).await;
        let Some(Last::Local(rec)) = p.undo.get().cloned() else { panic!("no undo") };
        undo(rec, Some(Deletion::Permanent), Arc::new(Undoing::default())).await
    })
}

/// SPANN: a photo copied over one there, stopped at its `.xmp`, whose name is taken meanwhile: Undo takes the
/// copy away and the photo replaced comes back. It was neither put back nor named.
#[test]
fn spann_a_photo_stopped_at_its_xmp_gives_back_the_one_it_replaced() {
    let d = made("undo-xmp");
    d.write("from/y.jpg", b"made up y");
    d.write("from/y.jpg.xmp", &vec![7; BIG]);
    d.write("to/y.jpg", b"theirs");
    let begun = |p: &Progress| p.files.load(Ordering::Relaxed) == 1;
    let replaced = crate::replaced::Replaced::Into(Deletion::TrashFolder);
    let (_, r, p) = rt().block_on(pasted_as(d.store("from"), &d.store("to"), (&["y.jpg"], true, replaced), begun, || d.write("to/y.jpg.xmp", b"another's")));
    assert_eq!((r.unwrap_err().0, d.text("to/y.jpg").as_deref()), ("error-exists", Some("made up y")));
    let report = undone(&d, &["y.jpg"], &p);
    assert_eq!((report.left.len(), report.trashed), (0, 1), "{report:?}");
    assert_eq!(["from/y.jpg", "to/y.jpg", "to/y.jpg.xmp"].map(|f| d.text(f)), ["made up y", "theirs", "another's"].map(|t| Some(t.to_string())));
}

/// SPANN: Cancel while the originals of a new folder go, some gone and the others not: Undo gives the
/// folder back whole, each file once.
#[test]
fn spann_cancelled_while_the_originals_go_all_come_back() {
    let d = Folders::new("undo-going");
    let names: Vec<String> = (0..300).map(|i| format!("{i:03}.jpg")).collect();
    names.iter().for_each(|n| d.write(&format!("from/f/{n}"), n.as_bytes()));
    let begun = |p: &Progress| {
        let some = p.removed.load(Ordering::Relaxed) > 0;
        p.cancel.store(some, Ordering::Relaxed);
        some
    };
    let (_, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["f/"], true, begun, || {}));
    assert_eq!(r.unwrap_err().0, "error-cancelled");
    let stayed = d.names("from/f").len();
    assert!(stayed > 0 && stayed < names.len(), "{stayed} stayed");
    let report = undone(&d, &["f/"], &p);
    assert_eq!((report.left.len(), report.done, report.trashed), (0, names.len(), stayed));
    assert_eq!((d.names("from/f"), d.names("to")), (names.clone(), Vec::new()));
    assert!(names.iter().all(|n| d.text(&format!("from/f/{n}")).as_ref() == Some(n)));
}

/// The move stopped, then undone: what had gone is back, no original of the folder is touched, and
/// what was copied of it stays where it arrived; merged into a folder there, the copies go and the file
/// they replaced comes back (SPANN).
#[test]
fn half_moved_then_undone_loses_nothing() {
    for merged in [false, true] {
        let d = made(if merged { "undo-merged" } else { "undo" });
        if merged {
            std::fs::create_dir_all(d.0.join("to/f/a")).unwrap();
            d.write("to/f/a/0.jpg", b"theirs");
        }
        let (_, _, p) = stopped_at_the_video(&d, false);
        let report = undone(&d, &PASTED, &p);
        all_there(&d, "from");
        assert_eq!(d.read("to/x.jpg"), None, "back, not twice");
        assert_eq!((report.left.len(), report.trashed), (0, if merged { 2 } else { 0 }), "{report:?}");
        assert_eq!(d.read("to/f/a/0.jpg"), Some(if merged { b"theirs".to_vec() } else { content("f/a/0.jpg") }));
        assert_eq!(d.read("to/f/a/1.jpg").is_some(), !merged);
    }
}
