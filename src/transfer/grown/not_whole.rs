//! A file that cannot be read whole from a folder opened through gvfs, or does not arrive whole
//! there (GVFSCO, 25/12): that file alone is left out and named, its original stays, nothing cut
//! takes its name, and the others go; the paste stops only when the place is gone or nothing
//! arrives any more. gvfs made of folders of this computer, the server a made-up name.

use super::*;
use crate::source::arrived::{LATE, NOT_WHOLE};

const GVFS: &str = "gvfs/ftp:host=made-up.example";

/// Once `file` is written under gvfs and closed, its server keeps `left` bytes of it.
fn late(file: PathBuf, left: u64) {
    let cut = file.clone();
    LATE.lock().unwrap().push((file, Box::new(move || std::fs::OpenOptions::new().write(true).open(cut).unwrap().set_len(left).unwrap())));
}

/// Of a folder read through gvfs, a photo shorter than it was, and one gone: only they are left
/// out, and stay.
#[test]
fn gvc_a_file_not_read_whole_from_gvfs_is_left_out() {
    for cut in [false, true] {
        let d = Folders::new(if cut { "gvc-from-move" } else { "gvc-from-copy" });
        let from = format!("from/{GVFS}");
        std::fs::create_dir_all(d.0.join(&from).join("f")).unwrap();
        d.write(&format!("{from}/f/a.mp4"), &vec![7; BIG]);
        for name in ["b.jpg", "c.jpg", "d.jpg"] {
            d.write(&format!("{from}/f/{name}"), b"photo");
        }
        let there = d.0.join(&from).join("f");
        assert!(d.store(&from).gvfs("f/b.jpg"), "read as gvfs");
        let change = || {
            std::fs::OpenOptions::new().write(true).open(there.join("b.jpg")).unwrap().set_len(2).unwrap();
            std::fs::remove_file(there.join("c.jpg")).unwrap();
        };
        let (gone, r, p) = rt().block_on(pasted(d.store(&from), &d.store("to"), &["f/"], cut, listed, change));
        assert_eq!((r, gone.len()), (Ok(()), 0), "the others go on");
        assert_eq!(not_read(&p), [("f/b.jpg".to_string(), crate::fault::FILE_SHRANK), ("f/c.jpg".to_string(), crate::source::NOT_FOUND)]);
        assert_eq!((d.names("to/f"), d.text("to/f/d.jpg").as_deref()), (vec!["a.mp4".to_string(), "d.jpg".to_string()], Some("photo")));
        assert_eq!(d.text(&format!("{from}/f/b.jpg")).as_deref(), Some("ph"));
        assert_eq!(d.text(&format!("{from}/f/d.jpg")).is_some(), !cut);
    }
}

/// The connection of gvfs gone while it is read: the paste stops at the first file it cannot
/// read, with no list of the others.
#[test]
fn gvc_the_connection_gone_stops_the_paste_from_gvfs() {
    let d = Folders::new("gvc-from-gone");
    let from = format!("from/{GVFS}");
    std::fs::create_dir_all(d.0.join(&from).join("f")).unwrap();
    d.write(&format!("{from}/f/a.mp4"), &vec![7; BIG]);
    for n in 0..20 {
        d.write(&format!("{from}/f/b{n:02}.jpg"), b"photo");
    }
    let mount = d.0.join(&from);
    let (gone, r, p) = rt().block_on(pasted(d.store(&from), &d.store("to"), &["f/"], false, listed, || std::fs::remove_dir_all(mount).unwrap()));
    assert!(r.is_err() && gone.is_empty(), "{r:?}, {gone:?}");
    assert!(not_read(&p).is_empty(), "{:?}", not_read(&p));
    assert!(!d.names("to/f").iter().any(|n| n.starts_with('b')), "{:?}", d.names("to/f"));
}

/// Into a folder of gvfs, a photo of which the server keeps a part: it alone is left out, chosen
/// or in a folder; its original stays, and its `.xmp` with it.
#[test]
fn gvc_a_file_not_whole_under_gvfs_is_left_out() {
    for (cut, folder) in [(false, false), (true, false), (false, true), (true, true)] {
        let d = Folders::new(&format!("gvc-to-{cut}-{folder}"));
        let to = format!("to/{GVFS}");
        std::fs::create_dir_all(d.0.join(&to)).unwrap();
        let top = if folder { "f/" } else { "" };
        for name in ["a.jpg", "b.jpg", "b.jpg.xmp", "c.jpg"] {
            d.write(&format!("from/{top}{name}"), b"photo");
        }
        late(d.0.join(format!("{to}/{top}b.jpg")), 2);
        let paths: &[&str] = if folder { &["f/"] } else { &["a.jpg", "b.jpg", "c.jpg"] };
        let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store(&to), paths, cut, listed, || {}));
        assert_eq!((r, not_read(&p)), (Ok(()), vec![(format!("{top}b.jpg"), NOT_WHOLE)]));
        assert_eq!(gone, if cut && !folder { vec!["a.jpg", "c.jpg"] } else { vec![] });
        for name in ["a.jpg", "c.jpg"] {
            assert_eq!(d.text(&format!("{to}/{top}{name}")).as_deref(), Some("photo"), "{name}");
            assert_eq!(d.text(&format!("from/{top}{name}")).is_some(), !cut, "{name}");
        }
        assert_eq!(d.read(&format!("{to}/{top}b.jpg")), None, "cut there");
        for name in ["b.jpg", "b.jpg.xmp"] {
            assert_eq!(d.text(&format!("from/{top}{name}")).as_deref(), Some("photo"), "{name}: the original");
        }
    }
}

/// `0.jpg` to `5.jpg` pasted under gvfs, chosen, each with its `.xmp`, or in a folder, without: there
/// an `.xmp` is a file as the others, and starts the count again. The server keeps a part only of
/// those of `bad`. `then` looks at the folders and at what the paste came to.
fn six(what: &str, cut: bool, folder: bool, bad: &[usize], then: impl FnOnce(&Folders, Done, [&str; 2])) {
    let d = Folders::new(&format!("gvc-{what}-{cut}-{folder}"));
    let (from, to) = if folder { ("from/f", format!("to/{GVFS}/f")) } else { ("from", format!("to/{GVFS}")) };
    std::fs::create_dir_all(d.0.join("to").join(GVFS)).unwrap();
    let names: Vec<String> = (0..6).map(|n| format!("{n}.jpg")).collect();
    for name in &names {
        d.write(&format!("{from}/{name}"), b"photo");
        if !folder {
            d.write(&format!("{from}/{name}.xmp"), b"its xmp");
        }
    }
    bad.iter().for_each(|n| late(d.0.join(format!("{to}/{n}.jpg")), 2));
    let paths: Vec<&str> = if folder { vec!["f/"] } else { names.iter().map(String::as_str).collect() };
    let done = rt().block_on(pasted(d.store("from"), &d.store(&format!("to/{GVFS}")), &paths, cut, listed, || {}));
    LATE.lock().unwrap().retain(|(file, _)| !file.starts_with(&d.0));
    then(&d, done, [from, &to]);
}

/// D346: the third file in a row stops the paste. A move takes no original of those left out, nor
/// of those it never came to, each looked for on the disk with its `.xmp`; nothing cut is there.
#[test]
fn gvc_the_third_in_a_row_stops_the_paste_and_every_original_stays() {
    for (cut, folder) in [(false, false), (true, false), (false, true), (true, true)] {
        six("third", cut, folder, &[1, 2, 3], |d, (gone, r, p), [from, to]| {
            assert_eq!(r, Err((NOT_WHOLE, "3.jpg".to_string())));
            assert_eq!(not_read(&p).len(), 3, "the three, not the others: {:?}", not_read(&p));
            for n in 1..6 {
                assert_eq!(d.text(&format!("{from}/{n}.jpg")).as_deref(), Some("photo"), "{n}: the original");
                assert_eq!(d.text(&format!("{from}/{n}.jpg.xmp")).as_deref(), (!folder).then_some("its xmp"), "{n}: its xmp");
                assert_eq!(d.read(&format!("{to}/{n}.jpg")), None, "{n}: there");
            }
            assert_eq!(d.text(&format!("{to}/0.jpg")).as_deref(), Some("photo"));
            // Only the one that arrived goes, not from a folder that stays.
            let went = cut && !folder;
            assert_eq!((gone.len(), d.read(&format!("{from}/0.jpg")).is_some()), (usize::from(went), !went), "{gone:?}");
        });
    }
}

/// D346: two that fail, one that arrives, two that fail: the paste goes on to its end.
#[test]
fn gvc_one_that_arrives_starts_the_count_again() {
    for (cut, folder) in [(false, false), (true, false), (false, true), (true, true)] {
        six("again", cut, folder, &[0, 1, 3, 4], |d, (_, r, p), [from, to]| {
            assert_eq!((r, not_read(&p).len()), (Ok(()), 4));
            for n in 0..6 {
                let bad = [0, 1, 3, 4].contains(&n);
                assert_eq!(d.text(&format!("{to}/{n}.jpg")).as_deref(), (!bad).then_some("photo"), "{n}: there");
                assert_eq!(d.text(&format!("{from}/{n}.jpg")).is_some(), bad || !cut, "{n}: the original");
                assert_eq!(d.text(&format!("{from}/{n}.jpg.xmp")).is_some(), !folder && (bad || !cut), "{n}: its xmp");
            }
        });
    }
}

/// D346: the message of a paste stopped at the third names the three, and says how many files went
/// before it stopped.
#[test]
fn gvc_the_message_names_the_three() {
    for (lang, counted) in [("en", "1 of 6 files"), ("it", "1 file su 6")] {
        for cut in [false, true] {
            six(lang, cut, false, &[1, 2, 3], |_, (_, r, p), _| {
                let n = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["Made-up", "/made-up/"], &r, &p).unwrap();
                let text = crate::save_dialogs::plain(&n.text);
                println!("== {lang}, cut {cut}: {}\n{text}\n== Copy:\n{}", n.title, n.copy.unwrap_or_default());
                assert!(text.contains(counted) && text.contains("\n- 1.jpg\n- 2.jpg\n- 3.jpg\n") && !text.contains("4.jpg"), "{text}");
            });
        }
    }
}

/// What the message at the end of the paste `done` says, and what its Copy takes, without marks.
fn message(lang: &str, cut: bool, (_, r, p): &Done) -> [String; 2] {
    let n = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["Made-up", "/made-up/"], r, p).unwrap();
    [crate::save_dialogs::plain(&n.text), n.copy.unwrap()]
}

/// D347: stopped at the third, the message ends with how many files were not even tried; nothing
/// of it when there is none.
#[test]
fn gvc_the_message_counts_the_files_never_tried() {
    for (lang, cut, one, two) in [
        ("en", false, "The copy stopped after three files in a row did not arrive whole: one more file was not copied.", "The copy stopped after three files in a row did not arrive whole: 2 more files were not copied."),
        ("en", true, "The move stopped after three files in a row did not arrive whole: one more file was not moved.", "The move stopped after three files in a row did not arrive whole: 2 more files were not moved."),
        ("it", false, "La copia si è fermata dopo tre file di fila non arrivati interi: un altro file non è stato copiato.", "La copia si è fermata dopo tre file di fila non arrivati interi: altri 2 file non sono stati copiati."),
        ("it", true, "Lo spostamento si è fermato dopo tre file di fila non arrivati interi: un altro file non è stato spostato.", "Lo spostamento si è fermato dopo tre file di fila non arrivati interi: altri 2 file non sono stati spostati."),
    ] {
        let stayed = if lang == "en" { "The originals stayed where they were." } else { "Gli originali sono rimasti dov'erano." };
        for folder in [false, true] {
            for (bad, last) in [([1, 2, 3], format!("{stayed}\n{two}")), ([2, 3, 4], format!("{stayed}\n{one}")), ([3, 4, 5], stayed.to_string())] {
                six(&format!("rest-{lang}-{}", bad[0]), cut, folder, &bad, |_, done, _| {
                    for text in message(lang, cut, &done) {
                        assert!(text.ends_with(&format!("\n\n{last}")), "{last}\nnot at the end of\n{text}");
                    }
                });
            }
        }
    }
}

/// D347: two in a row, then the connection gone: stopped for that, and nothing is said of three.
#[test]
fn gvc_the_message_of_another_stop_says_nothing_of_three() {
    let d = Folders::new("gvc-other-stop");
    let to = format!("to/{GVFS}");
    let mount = d.0.join(&to);
    std::fs::create_dir_all(&mount).unwrap();
    let names = ["0.jpg", "1.jpg", "2.jpg", "3.jpg", "4.jpg"];
    names.iter().for_each(|n| d.write(&format!("from/{n}"), b"photo"));
    ["0.jpg", "1.jpg"].iter().for_each(|n| late(mount.join(n), 2));
    LATE.lock().unwrap().push((mount.join("2.jpg"), Box::new(move || std::fs::remove_dir_all(mount).unwrap())));
    let done = rt().block_on(pasted(d.store("from"), &d.store(&to), &names, false, listed, || {}));
    assert_eq!((&done.1, not_read(&done.2).len()), (&Err((NOT_WHOLE, "2.jpg".to_string())), 2));
    for text in message("en", false, &done) {
        let (_, names) = text.split_once("\n\n5 files were not copied: the originals stayed where they were.\n").unwrap_or_else(|| panic!("{text}"));
        // First the two not whole, with why, then the one it stopped at and those never begun (CONTI3).
        let names: Vec<_> = names.lines().map(|l| crate::source::name(l.split(": ").next().unwrap()).trim_start_matches("- ").to_string()).collect();
        assert_eq!(names, ["0.jpg", "1.jpg", "2.jpg", "3.jpg", "4.jpg"], "{text}");
    }
}

/// The folder of arrival gone with its connection: the paste stops there, with no list.
#[test]
fn gvc_the_connection_gone_stops_the_paste_into_gvfs() {
    let d = Folders::new("gvc-to-gone");
    let to = format!("to/{GVFS}");
    let mount = d.0.join(&to);
    std::fs::create_dir_all(&mount).unwrap();
    for name in ["a.jpg", "b.jpg"] {
        d.write(&format!("from/{name}"), b"photo");
    }
    LATE.lock().unwrap().push((mount.join("a.jpg"), Box::new(move || std::fs::remove_dir_all(mount).unwrap())));
    let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store(&to), &["a.jpg", "b.jpg"], true, listed, || {}));
    assert_eq!((r, not_read(&p), gone.len()), (Err((NOT_WHOLE, "a.jpg".to_string())), vec![], 0));
    assert_eq!(d.names("from"), ["a.jpg", "b.jpg", "f"]);
}
