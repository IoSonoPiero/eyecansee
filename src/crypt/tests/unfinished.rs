//! Originals whose deletion is cut short between their hidden name and the end of it (audit 24/12):
//! deleted at the next start, only when nothing is in doubt.

use super::*;
use crate::crypt::originals::{self, Promise, destroy_with};

/// `items` encrypted into `wanted`, and the program closed by force while it deletes the first
/// original: the hidden path that has now, and the only note of it, moved from the cache into the
/// folder "notes" of `d`.
fn cut(d: &Dir, items: &[PathBuf], wanted: &str, over: bool) -> (PathBuf, PathBuf) {
    let checked = lock(items, &d.at(wanted)).unwrap().checked.unwrap();
    originals::CUT.set(true);
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| destroy_with(checked, &Progress::default(), |_| (over, Promise::Gone))));
    originals::CUT.set(false);
    assert!(ended.is_err(), "not cut short");
    let name = tree(&d.at("in")).into_keys().find(|n| originals::is_hidden(n.rsplit('/').next().unwrap())).expect("no original under a hidden name");
    let hidden = name.split('/').fold(d.at("in"), |dir, n| dir.join(n));
    let notes = notes_with(&hidden);
    assert_eq!(notes.len(), 1, "not written down before it had the hidden name");
    std::fs::create_dir_all(d.at("notes")).unwrap();
    let note = d.at("notes").join(notes[0].file_name().unwrap());
    std::fs::copy(&notes[0], &note).unwrap();
    std::fs::remove_file(&notes[0]).unwrap();
    (hidden, note)
}

/// The notes of originals in the cache that name `path`.
fn notes_with(path: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(part::notes().unwrap()).into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|n| n.extension().is_some_and(|e| e == "originals") && std::fs::read_to_string(n).is_ok_and(|t| t.contains(path.to_str().unwrap()))).collect()
}

/// The one cut short goes at the next start, its note with it; the encrypted file opens with all of
/// it. Those whose turn had not come, still with their own names, stay.
#[test]
fn deleted_at_the_next_start() {
    for over in [false, true] {
        let d = Dir::new("unfinished");
        let src = folder(&d);
        let before = tree(&d.at("in"));
        let (hidden, note) = cut(&d, std::slice::from_ref(&src), "Trip.zip.age", over);
        tidy_in(&d.at("notes"));
        assert!(!hidden.exists(), "over {over}: still there");
        assert!(!note.exists(), "over {over}: the note stays");
        let after = tree(&d.at("in"));
        assert!(after.len() == before.len() - 1 && after.iter().all(|(name, what)| before[name] == *what), "over {over}: {after:?}");
        std::fs::create_dir(d.at("out")).unwrap();
        unlock(&d.at("Trip.zip.age"), &d.at("out")).unwrap();
        assert_eq!(tree(&d.at("out")), before, "over {over}");
    }
}

/// Each condition that is missing: the file stays as it is.
#[test]
fn kept_when_anything_is_in_doubt() {
    let data = b"a made-up photo";
    let change = |note: &Path, how: &dyn Fn(Vec<String>) -> Vec<String>| {
        let text = std::fs::read_to_string(note).unwrap();
        std::fs::write(note, how(text.split('\0').map(String::from).collect()).join("\0")).unwrap();
    };
    // Of a note with one file: start, encrypted file, size, SHA-256, count, path, size, identity, end.
    let field = |n: usize, to: &'static str| move |mut f: Vec<String>| {
        assert_eq!(f.len(), 9, "{f:?}");
        f[n] = to.into();
        f
    };
    type Doubt<'a> = (&'a str, bool, &'a dyn Fn(&Dir, &Path, &Path));
    let doubts: [Doubt; 13] = [
        ("a note of another program", false, &|_, _, note| change(note, &field(0, "another program"))),
        ("a note without its end", false, &|_, _, note| change(note, &|mut f| { f.pop(); f })),
        ("a note cut in the middle", false, &|_, _, note| change(note, &|mut f| { f.truncate(6); f })),
        ("a note of more files than it has", false, &|_, _, note| change(note, &field(4, "2"))),
        ("a file of another size", true, &|_, hidden, _| std::fs::write(hidden, [&data[..], b"!"].concat()).unwrap()),
        ("a disk that does not tell its files", true, &|_, _, note| change(note, &field(7, ""))),
        ("another disk", true, &|_, _, note| change(note, &|mut f| { f[7] = format!("1{}", f[7]); f })),
        ("another file as long", true, &|d, hidden, _| {
            // Made before the other goes, or it could have its number.
            let other = d.put("other", b"another content");
            assert_eq!(other.metadata().unwrap().len(), data.len() as u64);
            std::fs::remove_file(hidden).unwrap();
            std::fs::rename(other, hidden).unwrap();
        }),
        ("no encrypted file", true, &|d, _, _| std::fs::rename(d.at("a.jpg.age"), d.at("moved.age")).unwrap()),
        ("an encrypted file cut short", true, &|d, _, _| {
            let file = std::fs::File::options().write(true).open(d.at("a.jpg.age")).unwrap();
            file.set_len(file.metadata().unwrap().len() - 1).unwrap();
        }),
        ("an encrypted file with a byte changed", true, &|d, _, _| {
            let mut sealed = std::fs::read(d.at("a.jpg.age")).unwrap();
            *sealed.last_mut().unwrap() ^= 1;
            std::fs::write(d.at("a.jpg.age"), sealed).unwrap();
        }),
        ("another encrypted file as long", true, &|d, _, _| {
            let other = lock(&[d.put("elsewhere/a.jpg", b"another content")], &d.at("elsewhere/a.jpg.age")).unwrap().path;
            assert_eq!(other.metadata().unwrap().len(), d.at("a.jpg.age").metadata().unwrap().len());
            std::fs::rename(other, d.at("a.jpg.age")).unwrap();
        }),
        ("an encrypted file that says another size", true, &|_, _, note| change(note, &field(2, "7"))),
    ];
    for (what, stays, make) in doubts {
        let d = Dir::new("doubt");
        let (hidden, note) = cut(&d, &[d.put("in/a.jpg", data)], "a.jpg.age", false);
        make(&d, &hidden, &note);
        let before = std::fs::read(&hidden).unwrap();
        tidy_in(&d.at("notes"));
        assert_eq!(std::fs::read(&hidden).ok(), Some(before), "{what}: touched");
        // A whole note waits for a start that finds nothing in doubt.
        assert_eq!(note.exists(), stays, "{what}: the note");
    }
}

/// A note may name a file that never had a hidden name: it stays, and so does everything else.
#[test]
fn only_a_hidden_name_is_deleted() {
    let d = Dir::new("not-hidden");
    let (hidden, note) = cut(&d, &[d.put("in/a.jpg", b"a made-up photo")], "a.jpg.age", false);
    for name in ["mine.jpg", ".0123456789abcde", ".0123456789abcdef0", ".0123456789ABCDEF", "0123456789abcdef"] {
        let own = d.at("in").join(name);
        std::fs::rename(&hidden, &own).unwrap();
        let text = std::fs::read_to_string(&note).unwrap().replace(hidden.to_str().unwrap(), own.to_str().unwrap());
        d.put("notes/made-up.originals", text.as_bytes());
        std::fs::rename(&note, d.at("aside")).unwrap();
        tidy_in(&d.at("notes"));
        assert!(own.exists(), "{name} deleted");
        std::fs::rename(d.at("aside"), &note).unwrap();
        std::fs::rename(&own, &hidden).unwrap();
    }
}

/// Its disk is not there at the next start: done at the one after; and the window does not wait for it.
#[test]
fn done_once_its_disk_is_back() {
    let d = Dir::new("away");
    let (hidden, note) = cut(&d, &[d.put("in/a.jpg", b"a made-up photo")], "a.jpg.age", false);
    std::fs::rename(d.at("in"), d.at("unplugged")).unwrap();
    tidy_in(&d.at("notes"));
    assert!(note.exists(), "forgotten with its disk away");
    std::fs::rename(d.at("unplugged"), d.at("in")).unwrap();
    let silent = Silent::new(d.at("in"));
    let (tx, rx) = std::sync::mpsc::channel();
    let notes = d.at("notes");
    std::thread::spawn(move || tx.send(part::tidy_away(&notes)));
    let thread = rx.recv_timeout(Duration::from_secs(20)).expect("the start waited for the folder").unwrap();
    assert!(hidden.exists());
    drop(silent);
    thread.join().unwrap();
    assert!(!hidden.exists() && !note.exists());
}

/// The power goes: the encrypted file is back under its own hidden name too. It has its name
/// first, and then the original goes.
#[test]
fn the_encrypted_file_has_its_name_first() {
    let d = Dir::new("both");
    let (hidden, note) = cut(&d, &[d.put("in/a.jpg", b"a made-up photo")], "a.jpg.age", false);
    let part = crate::trash::part_name(&d.at("a.jpg.age"), 0);
    std::fs::rename(d.at("a.jpg.age"), &part).unwrap();
    d.put("notes/0", format!("{}\0{}", part.display(), d.at("a.jpg.age").display()).as_bytes());
    tidy_in(&d.at("notes"));
    assert!(d.at("a.jpg.age").exists() && !hidden.exists() && !note.exists());
}

/// The note does not tell what an original was called, nor what it held, nor the password; and a job
/// that ended leaves none.
#[test]
fn a_note_that_says_little() {
    let d = Dir::new("little");
    let (_, note) = cut(&d, &[d.put("in/secret name.jpg", b"made-up content")], "sealed.age", false);
    let text = std::fs::read_to_string(&note).unwrap();
    for never in ["secret name", "made-up content", "made-up test password"] {
        assert!(!text.contains(never), "{never}: {text:?}");
    }
    let src = d.put("in/b", b"b");
    let checked = lock(std::slice::from_ref(&src), &d.at("b.age")).unwrap().checked.unwrap();
    destroy_with(checked, &Progress::default(), |_| (false, Promise::Gone));
    assert!(!src.exists() && notes_with(&d.0).is_empty(), "a note left by a job that ended");
}
