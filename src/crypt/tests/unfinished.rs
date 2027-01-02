//! A destruction cut short (audit 24/12): the original under its hidden name is deleted at the next
//! start, only when nothing is in doubt; those whose turn had not come are asked about (D332).

use super::*;
use crate::crypt::{Remaining, keep};
use crate::crypt::originals::{self, Cut, Promise, destroy_with};
use crate::crypt::{disk, unfinished};
#[cfg(unix)]
use super::destroy::held;
use super::destroy::steps;

/// `items` encrypted into `wanted`, and the program closed by force while it deletes the first
/// original: the hidden path that has now, and the only note of it, moved from the data into the
/// folder "notes" of `d`.
pub(super) fn cut(d: &Dir, items: &[PathBuf], wanted: &str, over: bool) -> (PathBuf, PathBuf) {
    cut_at(Cut::Hidden, d, items, wanted, over)
}

/// `cut`, at the moment `at`.
fn cut_at(at: Cut, d: &Dir, items: &[PathBuf], wanted: &str, over: bool) -> (PathBuf, PathBuf) {
    let checked = lock(items, &d.at(wanted)).unwrap().checked.unwrap();
    originals::CUT.set(Some(at));
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| destroy_with(checked, &Progress::default(), |_| (over, Promise::Gone))));
    originals::CUT.set(None);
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

/// The notes of originals in the data that name `path`.
fn notes_with(path: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(unfinished::folder().unwrap()).into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|n| n.extension().is_some_and(|e| e == "originals") && std::fs::read_to_string(n).is_ok_and(|t| t.contains(path.to_str().unwrap()))).collect()
}

/// The one cut short goes at the next start, written over by then or not, and the encrypted file opens
/// with all of it. Those whose turn had not come, still with their own names, stay: asked about.
#[test]
fn deleted_at_the_next_start() {
    for (over, at) in [(false, Cut::Hidden), (true, Cut::Hidden), (true, Cut::WrittenOver)] {
        let d = Dir::new("unfinished");
        let src = folder(&d);
        let before = tree(&d.at("in"));
        let (hidden, note) = cut_at(at, &d, std::slice::from_ref(&src), "Trip.zip.age", over);
        let left = tidy_in(&d.at("notes"));
        assert!(!hidden.exists(), "over {over}: still there");
        assert!(note.exists() && left.len() == 3 && left.iter().all(|l| l.unreached() && !l.alone() && l.path.exists()), "over {over}: {left:?}");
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
    // Of a note with one file: start, encrypted file, size, SHA-256, count, path, size, identity,
    // date, name, disk, day, days waited, end.
    let field = |n: usize, to: &'static str| move |mut f: Vec<String>| {
        assert_eq!(f.len(), 14, "{f:?}");
        f[n] = to.into();
        f
    };
    /// Whether the user is asked about the file, told that it may be the only copy or not.
    #[derive(Debug, PartialEq)]
    enum Asked {
        No,
        Yes,
        Alone,
    }
    use Asked::{Alone, No, Yes};
    type Doubt<'a> = (&'a str, bool, Asked, &'a dyn Fn(&Dir, &Path, &Path));
    let doubts: [Doubt; 13] = [
        ("a note of another program", false, No, &|_, _, note| change(note, &field(0, "another program"))),
        ("a note without its end", false, No, &|_, _, note| change(note, &|mut f| { f.pop(); f })),
        ("a note cut in the middle", false, No, &|_, _, note| change(note, &|mut f| { f.truncate(6); f })),
        ("a note of more files than it has", false, No, &|_, _, note| change(note, &field(4, "2"))),
        ("a file of another size", true, No, &|_, hidden, _| std::fs::write(hidden, [&data[..], b"!"].concat()).unwrap()),
        ("a disk that does not tell its files", true, Yes, &|_, _, note| change(note, &field(7, ""))),
        ("another disk", true, Yes, &|_, _, note| change(note, &|mut f| { f[7] = format!("1{}", f[7]); f })),
        ("another file as long", true, No, &|d, hidden, _| {
            // Made before the other goes, or it could have its number.
            let other = d.put("other", b"another content");
            assert_eq!(other.metadata().unwrap().len(), data.len() as u64);
            std::fs::remove_file(hidden).unwrap();
            std::fs::rename(other, hidden).unwrap();
        }),
        ("no encrypted file", true, Alone, &|d, _, _| std::fs::rename(d.at("a.jpg.age"), d.at("moved.age")).unwrap()),
        ("an encrypted file cut short", true, Alone, &|d, _, _| {
            let file = std::fs::File::options().write(true).open(d.at("a.jpg.age")).unwrap();
            file.set_len(file.metadata().unwrap().len() - 1).unwrap();
        }),
        ("an encrypted file with a byte changed", true, Alone, &|d, _, _| {
            let mut sealed = std::fs::read(d.at("a.jpg.age")).unwrap();
            *sealed.last_mut().unwrap() ^= 1;
            std::fs::write(d.at("a.jpg.age"), sealed).unwrap();
        }),
        ("another encrypted file as long", true, Alone, &|d, _, _| {
            let other = lock(&[d.put("elsewhere/a.jpg", b"another content")], &d.at("elsewhere/a.jpg.age")).unwrap().path;
            assert_eq!(other.metadata().unwrap().len(), d.at("a.jpg.age").metadata().unwrap().len());
            std::fs::rename(other, d.at("a.jpg.age")).unwrap();
        }),
        ("an encrypted file that says another size", true, Alone, &|_, _, note| change(note, &field(2, "7"))),
    ];
    for (what, stays, asked, make) in doubts {
        let d = Dir::new("doubt");
        let (hidden, note) = cut(&d, &[d.put("in/a.jpg", data)], "a.jpg.age", false);
        make(&d, &hidden, &note);
        let before = std::fs::read(&hidden).unwrap();
        let left = tidy_in(&d.at("notes"));
        assert_eq!(std::fs::read(&hidden).ok(), Some(before), "{what}: touched");
        // A whole note waits for a start that finds nothing in doubt.
        assert_eq!(note.exists(), stays, "{what}: the note");
        let said = match left.as_slice() {
            [] => No,
            [one] => {
                assert_eq!((&one.path, one.len), (&hidden, data.len() as u64), "{what}");
                if one.alone() { Alone } else { Yes }
            }
            _ => panic!("{what}: {left:?}"),
        };
        assert_eq!(said, asked, "{what}");
    }
}

/// R15.2: an encrypted file that another program has open (Windows, 32 and 33) is there: whether it is whole is
/// known at another start, and nobody is told that the original may be the only copy. Any other error, or
/// the same numbers on Linux (a broken pipe), is as before. In Windows, whole: `win::`.
#[test]
fn an_encrypted_file_in_use_is_not_known_yet() {
    let said = |code| Err::<(), _>(format!("the encrypted file \"/made-up (os error 7)\" cannot be read: made up (os error {code})"));
    for (windows, code, waits) in [(true, 32, true), (true, 33, true), (true, 2, false), (true, 5, false), (false, 32, false), (false, 13, false)] {
        assert_eq!(unfinished::known(windows, said(code)).is_err(), waits, "windows {windows}, {code}");
    }
    assert!(matches!(unfinished::known(true, Ok(7)), Ok(Ok(7))));
    assert!(matches!(unfinished::known(true, Err::<(), _>("not as it was".into())), Ok(Err(_))));
}

/// `cut` of one file on a disk that does not tell its files: the start asks about it.
fn asked_about(d: &Dir) -> (Remaining, PathBuf) {
    let (hidden, note) = cut(d, &[d.put("in/a.jpg", b"a made-up photo")], "a.jpg.age", false);
    let mut said: Vec<String> = std::fs::read_to_string(&note).unwrap().split('\0').map(String::from).collect();
    said[7].clear();
    std::fs::write(&note, said.join("\0")).unwrap();
    let mut left = tidy_in(&d.at("notes"));
    assert!(left.len() == 1 && left[0].path == hidden && !left[0].alone(), "{left:?}");
    (left.remove(0), note)
}

/// Under its hidden name before a byte is written over, and once it all was: the next start deletes it
/// only with its encrypted file there and whole. Without, or with a byte of that changed, it stays and
/// is asked about as the only copy that may be left, which can still have a part in clear.
#[test]
fn one_to_write_over_goes_only_with_a_whole_encrypted_file() {
    let data = b"a made-up photo";
    for at in [Cut::Hidden, Cut::WrittenOver] {
        for sealed in ["whole", "changed", "gone"] {
            let d = Dir::new("over-asked");
            let (hidden, note) = cut_at(at, &d, &[d.put("in/a.jpg", data)], "a.jpg.age", true);
            let before = std::fs::read(&hidden).unwrap();
            assert_eq!(before == data, at == Cut::Hidden);
            let age = d.at("a.jpg.age");
            match sealed {
                "gone" => std::fs::remove_file(&age).unwrap(),
                "changed" => {
                    let mut bytes = std::fs::read(&age).unwrap();
                    *bytes.last_mut().unwrap() ^= 1;
                    std::fs::write(&age, bytes).unwrap();
                }
                _ => {}
            }
            let left = tidy_in(&d.at("notes"));
            if sealed == "whole" {
                assert!(left.is_empty() && !hidden.exists() && !note.exists(), "{at:?}: {left:?}");
            } else {
                assert!(matches!(&left[..], [one] if one.path == hidden && one.alone() && !one.unreached()), "{at:?}, {sealed}: {left:?}");
                assert!(note.exists() && std::fs::read(&hidden).unwrap() == before, "{at:?}, {sealed}");
            }
        }
    }
}

/// Five originals and the destruction cut short at the first: the hidden path of that one, the others
/// in the order of the job, and the note.
fn five(d: &Dir) -> (PathBuf, Vec<PathBuf>, PathBuf) {
    let all: Vec<PathBuf> = (0..5).map(|n| d.put(&format!("in/{n}.jpg"), format!("made-up photo {n}").as_bytes())).collect();
    let (hidden, note) = cut(d, &all, "five.zip.age", false);
    (hidden, all[1..].to_vec(), note)
}

fn paths(left: &[Remaining]) -> Vec<PathBuf> {
    left.iter().map(|l| l.path.clone()).collect()
}

/// Those whose turn had not come, only if they are as they were encrypted: not one changed since (as
/// long as before or not), moved, renamed or gone, which are the user's.
#[test]
fn the_ones_not_reached_are_asked_about_if_unchanged() {
    let d = Dir::new("unreached");
    let (hidden, others, note) = five(&d);
    let changed = std::fs::read(&others[0]).unwrap().iter().map(|b| b ^ 1).collect::<Vec<_>>();
    let later = others[0].metadata().unwrap().modified().unwrap() + Duration::from_secs(5);
    std::fs::write(&others[0], &changed).unwrap();
    std::fs::File::options().write(true).open(&others[0]).unwrap().set_modified(later).unwrap();
    std::fs::rename(&others[1], d.at("in/renamed.jpg")).unwrap();
    let left = tidy_in(&d.at("notes"));
    assert_eq!(paths(&left), others[2..]);
    assert!(left.iter().all(|l| l.unreached() && !l.alone()) && !hidden.exists() && note.exists());
    assert_eq!((std::fs::read(&others[0]).unwrap(), std::fs::read(d.at("in/renamed.jpg")).unwrap()), (changed, b"made-up photo 2".to_vec()));
    // Not answered: again at the next start. Gone meanwhile, nothing is asked, and the note goes.
    assert_eq!(paths(&tidy_in(&d.at("notes"))), others[2..]);
    others[2..].iter().for_each(|p| std::fs::remove_file(p).unwrap());
    assert!(tidy_in(&d.at("notes")).is_empty() && !note.exists());
}

/// The thumbnails and the data of those gone leave the cache too, which the job had no time for: under
/// every place they were seen through; not those of the ones still there, nor another file's. Also with
/// the folder made canonical, as the program has it: on Windows with "\\?\", which the cache has not.
#[test]
fn the_traces_of_those_gone_are_erased() {
    use crate::thumbcache::{load_meta, save_meta, written};
    for canonical in [false, true] {
        // A folder for each: what was just erased is not saved again (`thumbcache::ERASED`).
        let mut d = Dir::new(&format!("traces-{canonical}"));
        if canonical {
            d.0 = d.0.canonicalize().unwrap();
        }
        let (hidden, others, _) = five(&d);
        // Not written over by `five`: as it was.
        let meta = hidden.metadata().unwrap();
        let (first_len, first_date) = (meta.len(), meta.modified().unwrap());
        let first = d.at("in/0.jpg");
        let seen = |path: &Path, from: &Path| {
            let rest = path.strip_prefix(from).unwrap().components().map(|c| c.as_os_str().to_str().unwrap().to_string()).collect::<Vec<_>>().join("/");
            (format!("{}/", crate::source::shown_path(&from.display().to_string()).trim_end_matches(['/', '\\'])), crate::source::File { path: rest, size: 7, modified: "m".into() })
        };
        // As a folder that leads to theirs shows them (audit 30/12 N43.1): of the size and the date they had.
        std::fs::create_dir(d.at("link")).unwrap();
        let (len, date) = (first_len, crate::source::listed_date(first_date).unwrap());
        let linked = |name: &str, size: u64| {
            let (source, file) = seen(&d.at("link").join(name), &d.0);
            (source, crate::source::File { size, modified: date.clone(), ..file })
        };
        let all = [seen(&first, &d.0), seen(&first, &d.at("in")), linked("0.jpg", len), seen(&others[0], &d.0), seen(&d.at("in/never encrypted.jpg"), &d.0), linked("never encrypted.jpg", len)];
        all.iter().for_each(|(source, file)| save_meta(source, file, "{}".into()));
        assert!(written(Duration::from_secs(60)));
        let there = || all.iter().map(|(source, file)| load_meta(source, file).is_some()).collect::<Vec<_>>();
        assert_eq!(there(), [true; 6]);
        let left = tidy_in(&d.at("notes"));
        assert!(written(Duration::from_secs(60)));
        assert_eq!(there(), [false, false, false, true, true, true]);
        assert_eq!(left[0].delete(), Ok(()));
        assert!(written(Duration::from_secs(60)));
        assert_eq!(there(), [false, false, false, false, true, true]);
    }
}

/// CACRET: also what the cache has of one gone from before its last change, seen through a share of the
/// network, whose folder leads nowhere else: no file of that name is there any more. Not of a folder of this
/// computer, nor of a file still there.
#[test]
fn the_traces_seen_through_a_share_are_erased() {
    use crate::thumbcache::{load_meta, save_meta, written};
    for share in [true, false] {
        let d = Dir::new(&format!("traces-share-{share}"));
        let (.., note) = five(&d);
        // So that the folders are there; and one of the same name as the one gone, not the same.
        d.put("share/1.jpg", b"made-up photo, another");
        d.put("other/0.jpg", b"made-up photo, one more");
        let source = format!("{}/", crate::source::shown_path(&d.0.display().to_string()));
        let all = ["share/0.jpg", "other/0.jpg", "share/1.jpg", "share/never encrypted.jpg"].map(|path| crate::source::File { path: path.into(), size: 7, modified: "m".into() });
        all.iter().for_each(|file| save_meta(&source, file, "{}".into()));
        assert!(written(Duration::from_secs(60)));
        // In this thread, not `tidy_in`'s own: `AS_NETWORK` is of each thread.
        crate::watch::AS_NETWORK.set(share);
        unfinished::finish(&note, &mut Vec::new());
        crate::watch::AS_NETWORK.set(false);
        assert!(written(Duration::from_secs(60)));
        assert_eq!(all.map(|file| load_meta(&source, &file).is_some()), [!share, true, true, true], "a share: {share}");
    }
}

/// Kept or deleted, each is asked about once: the note forgets it, and goes with the last.
#[test]
fn answered_once() {
    let d = Dir::new("answered");
    let (_, others, note) = five(&d);
    let left = tidy_in(&d.at("notes"));
    assert_eq!(paths(&left), others);
    keep(&left[..2]);
    assert!(note.exists() && others.iter().all(|p| p.exists()));
    let left = tidy_in(&d.at("notes"));
    assert_eq!(paths(&left), others[2..], "asked again of those kept");
    assert_eq!(left[0].delete(), Ok(()));
    assert!(!others[2].exists() && note.exists() && d.at("five.zip.age").exists());
    keep(&left[1..]);
    assert!(!note.exists() && others[3].exists() && tidy_in(&d.at("notes")).is_empty());
    assert_eq!(tree_names(&d.at("notes")), [""; 0]);
}

/// Without the encrypted file, or with one that is not whole, they may be the only copies: said so.
#[test]
fn the_ones_not_reached_may_be_the_only_copies() {
    for cut_short in [false, true] {
        let d = Dir::new("unreached-alone");
        let (hidden, others, _) = five(&d);
        let sealed = d.at("five.zip.age");
        if cut_short {
            let file = std::fs::File::options().write(true).open(&sealed).unwrap();
            file.set_len(file.metadata().unwrap().len() - 1).unwrap();
        } else {
            std::fs::remove_file(&sealed).unwrap();
        }
        let left = tidy_in(&d.at("notes"));
        assert_eq!(paths(&left), [&[hidden][..], &others].concat());
        assert!(left.iter().all(Remaining::alone));
    }
}

/// Cancel is the user's own answer: the originals it leaves are not asked about.
#[test]
fn nothing_asked_after_cancel() {
    let d = Dir::new("cancelled");
    let src = d.put("in/a.jpg", b"a made-up photo");
    let checked = lock(std::slice::from_ref(&src), &d.at("a.age")).unwrap().checked.unwrap();
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    destroy_with(checked, &p, |_| (false, Promise::Gone));
    assert!(src.exists() && notes_with(&d.0).is_empty());
}

/// Deleted as the user asked: the file and its note, not the encrypted file. Gone by itself meanwhile
/// is the same.
#[test]
fn deleted_when_asked() {
    for gone in [false, true] {
        let d = Dir::new("asked");
        let (left, note) = asked_about(&d);
        if gone {
            std::fs::remove_file(&left.path).unwrap();
        }
        assert_eq!(left.delete(), Ok(()));
        assert!(!left.path.exists() && !note.exists() && d.at("a.jpg.age").exists(), "gone {gone}");
        assert!(tidy_in(&d.at("notes")).is_empty());
    }
}

/// Another file in its place, or no encrypted file any more, between the question and the answer:
/// it stays, with its note; a link there is not followed.
#[test]
fn not_deleted_when_it_is_not_what_was_asked() {
    use crate::crypt::Left;
    let d = Dir::new("asked-changed");
    let (left, note) = asked_about(&d);
    let sealed = d.at("a.jpg.age");
    std::fs::rename(&sealed, d.at("moved.age")).unwrap();
    assert_eq!(left.delete(), Err(Left::NoCopy));
    std::fs::rename(d.at("moved.age"), &sealed).unwrap();
    std::fs::rename(&left.path, d.at("aside")).unwrap();
    std::fs::write(&left.path, b"another content").unwrap();
    assert_eq!(left.delete(), Err(Left::Changed));
    assert_eq!(std::fs::read(&left.path).unwrap(), b"another content");
    #[cfg(unix)]
    {
        std::fs::remove_file(&left.path).unwrap();
        std::os::unix::fs::symlink(d.at("aside"), &left.path).unwrap();
        assert!(matches!(left.delete(), Err(Left::Refused(_))));
        assert!(left.path.symlink_metadata().is_ok());
        assert!(tidy_in(&d.at("notes")).is_empty(), "asked about a link");
    }
    assert!(note.exists() && d.at("aside").exists());
}

/// The note stays while another original it names is on a disk not connected now, and that one is not
/// asked about.
#[test]
fn the_note_waits_for_the_others() {
    let d = Dir::new("asked-others");
    let (left, note) = asked_about(&d);
    let away = d.at("away/.0123456789abcdef");
    let text = std::fs::read_to_string(&note).unwrap();
    let mut said: Vec<&str> = text.split('\0').collect();
    said[4] = "2";
    // Before the day, the days waited and the end.
    let end = said.len() - 3;
    let away = away.to_str().unwrap();
    said.splice(end..end, [away, "3", "", "", "", ""]);
    std::fs::write(&note, said.join("\0")).unwrap();
    let asked = tidy_in(&d.at("notes"));
    assert_eq!(asked.iter().map(|l| &l.path).collect::<Vec<_>>(), [&left.path]);
    assert_eq!(asked[0].delete(), Ok(()));
    assert!(!left.path.exists() && note.exists(), "the other one forgotten");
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
        assert!(tidy_in(&d.at("notes")).is_empty(), "{name} asked about");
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
    assert!(tidy_in(&d.at("notes")).is_empty(), "asked about with its disk away");
    assert!(note.exists(), "forgotten with its disk away");
    std::fs::rename(d.at("unplugged"), d.at("in")).unwrap();
    let silent = Silent::new(d.at("in"));
    let (tx, rx) = std::sync::mpsc::channel();
    let notes = d.at("notes");
    std::thread::spawn(move || tx.send(part::tidy_away(&[notes])));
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

/// Whole under its hidden name, and those not reached that the user has deleted: written over before
/// they go, as the job would have, where that helps; elsewhere only deleted.
#[test]
fn written_over_at_the_next_start_too() {
    for (kind, over) in [("ext4", true), ("btrfs", false)] {
        let d = Dir::new(&format!("over-later-{kind}"));
        disk::pretend::mount(&d.0, kind);
        let data = bytes(100_000);
        let all = [d.put("in/a.jpg", &data), d.put("in/b.jpg", &data)];
        let (hidden, note) = cut(&d, &all, "two.zip.age", over);
        // Kept open, what was in them can be read once they are gone; on Windows their names would stay too.
        #[cfg(unix)]
        let mut open = [&hidden, &all[1]].map(|path| std::fs::File::open(path).unwrap());
        #[cfg(unix)]
        assert!(open.iter_mut().all(|file| held(file) == data), "{kind}: not whole before");
        let written_over = || steps(&d.at("in")).contains(&"written over");
        written_over();
        let mut left = Vec::new();
        unfinished::finish(&note, &mut left);
        assert!(!hidden.exists() && paths(&left) == all[1..], "{kind}: {left:?}");
        assert_eq!(written_over(), over, "{kind}: the one cut short");
        assert_eq!(left[0].delete(), Ok(()), "{kind}");
        assert_eq!(written_over(), over, "{kind}: the one not reached");
        assert!(tree_names(&d.at("in")).is_empty() && !note.exists(), "{kind}");
        #[cfg(unix)]
        for file in &mut open {
            let now = held(file);
            assert!(now.len() == data.len() && (now != data) == over, "{kind}: written over: {}", now != data);
        }
    }
}

/// One not reached that the user has deleted, and that is cut short too: it has the hidden name of the
/// note by then, not its own, and the next start ends it.
#[test]
fn one_deleted_as_asked_and_cut_short_is_ended_too() {
    let d = Dir::new("asked-cut");
    disk::pretend::mount(&d.0, "ext4");
    let (_, others, note) = five(&d);
    let left = tidy_in(&d.at("notes"));
    originals::CUT.set(Some(Cut::WrittenOver));
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| left[0].delete()));
    originals::CUT.set(None);
    assert!(ended.is_err(), "not cut short");
    let there = tree_names(&d.at("in"));
    assert!(!others[0].exists() && there.len() == 4 && there.iter().any(|n| originals::is_hidden(n)), "{there:?}");
    assert_eq!(paths(&tidy_in(&d.at("notes"))), others[1..]);
    assert!(tree_names(&d.at("in")).len() == 3 && note.exists());
}

/// One that could not be opened at the start, and was changed since, as long as before: it stays. What
/// it was like is known all the same, and one that did not change goes.
#[test]
fn one_that_could_not_be_opened_is_looked_at_again() {
    #[cfg(unix)]
    crate::test_skip::as_a_user();
    let d = Dir::new("not-opened");
    let (_, others, note) = five(&d);
    // Open in another program, which lets no other have it (Windows); not to be read (Linux).
    let mut how = std::fs::File::options();
    how.read(true).write(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 0);
    let mut open = how.open(&others[0]).unwrap();
    #[cfg(unix)]
    let mode = |mode| std::fs::set_permissions(&others[0], std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    #[cfg(unix)]
    mode(0o000);
    assert!(std::fs::File::open(&others[0]).is_err());
    let left = tidy_in(&d.at("notes"));
    assert_eq!(paths(&left), others);
    let changed = b"MADE-UP PHOTO 1";
    let later = open.metadata().unwrap().modified().unwrap() + Duration::from_secs(5);
    open.write_all(changed).unwrap();
    open.set_modified(later).unwrap();
    drop(open);
    #[cfg(unix)]
    mode(0o600);
    assert_eq!(left[0].delete(), Err(crate::crypt::Left::Changed));
    assert!(std::fs::read(&others[0]).unwrap() == changed && note.exists());
    assert_eq!(left[1].delete(), Ok(()));
    assert_eq!(paths(&tidy_in(&d.at("notes"))), others[2..]);
}

/// As it is told without opening it to read is as it is told with.
#[test]
fn looked_at_or_opened_the_same() {
    let d = Dir::new("looked-at");
    let file = d.put("a", b"made up");
    assert_eq!(list::peek(&file).unwrap().1, list::open(&file).unwrap().1);
    assert!(list::peek(&d.0).is_err() && list::peek(&d.at("none")).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&file, d.at("link")).unwrap();
        assert!(list::peek(&d.at("link")).is_err());
    }
}

/// Another disk at the path of theirs, empty or with files of the same names, sizes and dates: nothing
/// is deleted nor asked there, and the note waits, as it is, for its own. The note does not say which
/// disk that is. The identities are made up.
#[test]
fn the_note_waits_for_its_own_disk() {
    let d = Dir::new("own-disk");
    let at = d.at("in");
    disk::pretend::connect(&at, Some("made-up disk one"));
    let (hidden, others, note) = five(&d);
    // Without the day it was followed: it can change meanwhile.
    let said = || std::fs::read_to_string(&note).ok().map(|text| text.split('\0').rev().skip(3).map(String::from).collect::<Vec<_>>());
    let text = said();
    assert!(text.is_some() && !format!("{text:?}").contains("made-up disk"), "{text:?}");
    let dates = others.iter().map(|p| p.metadata().unwrap().modified().unwrap()).collect::<Vec<_>>();
    std::fs::rename(&at, d.at("unplugged")).unwrap();
    std::fs::create_dir(&at).unwrap();
    disk::pretend::connect(&at, Some("made-up disk two"));
    for full in [false, true] {
        if full {
            for (n, (path, date)) in others.iter().zip(&dates).enumerate() {
                std::fs::write(path, format!("made-up photo {}", n + 1)).unwrap();
                std::fs::File::options().write(true).open(path).unwrap().set_modified(*date).unwrap();
            }
        }
        let left = tidy_in(&d.at("notes"));
        assert!(left.is_empty(), "full {full}: {left:?}");
        assert_eq!(said(), text, "full {full}: the note");
    }
    std::fs::rename(&at, d.at("two")).unwrap();
    std::fs::rename(d.at("unplugged"), &at).unwrap();
    disk::pretend::connect(&at, Some("made-up disk one"));
    let left = tidy_in(&d.at("notes"));
    assert!(!hidden.exists() && paths(&left) == others, "{left:?}");
    // Changed again between the question and the answer, the file there or not.
    std::fs::rename(&at, d.at("unplugged")).unwrap();
    std::fs::rename(d.at("two"), &at).unwrap();
    disk::pretend::connect(&at, Some("made-up disk two"));
    std::fs::remove_file(&others[1]).unwrap();
    assert!(left[..2].iter().all(|l| matches!(l.delete(), Err(crate::crypt::Left::Refused(_)))));
    assert!(others[0].exists());
    std::fs::rename(&at, d.at("two")).unwrap();
    std::fs::rename(d.at("unplugged"), &at).unwrap();
    disk::pretend::connect(&at, Some("made-up disk one"));
    assert_eq!(paths(&tidy_in(&d.at("notes"))), others);
}

/// A disk that does not say which it is: nothing of theirs there, only the encrypted file, there and
/// whole, tells that they are gone and not somewhere else.
#[test]
fn on_a_disk_not_known_the_encrypted_file_tells() {
    let d = Dir::new("unknown-disk");
    disk::pretend::connect(&d.0, None);
    let (hidden, others, note) = five(&d);
    others.iter().chain([&hidden]).for_each(|p| std::fs::remove_file(p).unwrap());
    let (sealed, away) = (d.at("five.zip.age"), d.at("away.age"));
    std::fs::rename(&sealed, &away).unwrap();
    assert!(tidy_in(&d.at("notes")).is_empty() && note.exists(), "forgotten");
    std::fs::rename(&away, &sealed).unwrap();
    assert!(tidy_in(&d.at("notes")).is_empty() && !note.exists(), "never forgotten");
}

/// The day the notes of the tests below are written, made up.
const WRITTEN: i64 = 20_000;

/// `five` on a disk taken out since, its note written on the day `WRITTEN`.
fn five_away(d: &Dir) -> (PathBuf, Vec<PathBuf>, PathBuf) {
    disk::pretend::connect(&d.at("in"), Some("made-up disk"));
    let five = five(d);
    let mut said: Vec<String> = std::fs::read_to_string(&five.2).unwrap().split('\0').map(String::from).collect();
    let day = said.len() - 3;
    said[day] = WRITTEN.to_string();
    std::fs::write(&five.2, said.join("\0")).unwrap();
    std::fs::rename(d.at("in"), d.at("unplugged")).unwrap();
    five
}

/// What a start on the day `day` finds to ask.
fn start_on(day: i64, note: &Path) -> Vec<PathBuf> {
    let mut left = Vec::new();
    unfinished::finish_on(day, note, &mut left);
    paths(&left)
}

/// A disk that never comes back: its note goes after a year, not a day before, and nothing else. Back
/// once, the year begins again.
#[test]
fn a_note_waits_a_year_for_its_disk() {
    let d = Dir::new("a-year");
    let (_, others, note) = five_away(&d);
    let mut day = WRITTEN;
    let mut almost_a_year = || {
        for days in [1, 0, 29, 100, 100, 100, 34] {
            day += days;
            assert!(start_on(day, &note).is_empty() && note.exists(), "day {}", day - WRITTEN);
        }
        day
    };
    let day = almost_a_year();
    std::fs::rename(d.at("unplugged"), d.at("in")).unwrap();
    assert_eq!(start_on(day + 1, &note), others);
    std::fs::rename(d.at("in"), d.at("unplugged")).unwrap();
    for days in [100, 200, 300, 364] {
        assert!(start_on(day + 1 + days, &note).is_empty() && note.exists(), "{days} days again");
    }
    assert!(start_on(day + 1 + 365, &note).is_empty() && !note.exists(), "kept for more than a year");
    assert_eq!(tree_names(&d.at("unplugged")).len(), others.len());
}

/// A clock ten years ahead or behind, at one start or at every other one, takes no note away before
/// its time, and none is kept for good by it.
#[test]
fn a_wrong_clock_costs_no_note_and_keeps_none() {
    const WRONG: i64 = 3650;
    for wrong in [WRONG, -WRONG] {
        let d = Dir::new(&format!("clock-{wrong}"));
        let (.., note) = five_away(&d);
        for day in 0..50 {
            for clock in [WRITTEN + day + wrong, WRITTEN + day] {
                assert!(start_on(clock, &note).is_empty() && note.exists(), "clock wrong by {wrong}: forgotten on the day {day}");
            }
        }
        // Wrong at the last start, right from then on.
        start_on(WRITTEN + 50 + wrong, &note);
        let gone = (50..=WRONG).step_by(10).find(|day| { start_on(WRITTEN + day, &note); !note.exists() });
        assert!(gone.is_some_and(|day| (250..=420).contains(&day)), "clock wrong by {wrong}: gone on the day {gone:?}");
    }
}
