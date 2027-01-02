//! D16D (24/12): a file pasted under a free name never has it before it is whole, on this computer
//! and on an SFTP server (`sftp::tests::fake`, folder `/up/`). A writer let go halfway stands for a
//! program killed: nothing of it runs any more. Made-up names and contents.

use std::path::{Path, PathBuf};

use bytes::Bytes;

use super::*;
use crate::replace::write_replacing;
use crate::sftp::tests::fake::{self, Renames};

/// A made-up file, three pieces of a copy long. Two are given to see one on the disk: `opendal`
/// keeps the last piece it was given in memory until the next one, or the closing
/// (`oio::PositionWriter`), so a file given one piece only stays empty.
const PIECE: usize = 1 << 20;
static WHOLE: &[u8] = &[7; 3 * PIECE];

type Sender = tokio::sync::mpsc::Sender<std::io::Result<Bytes>>;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// A folder of this computer for one test, and its store.
fn folder(what: &str) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-fresh-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, op)
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// The paste of a new file `path` of `size` bytes under way, and what gives it its bytes.
fn paste(op: &Store, path: &str, size: u64) -> (Sender, tokio::task::JoinHandle<Result<(), Error>>) {
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    let (op, path) = (op.clone(), path.to_string());
    (tx, tokio::spawn(async move { write_replacing(&op, &path, size, rx, Some(false), None, None).await.map(drop) }))
}

/// The paste of the whole file `data`.
async fn whole(op: &Store, path: &str, size: u64, data: &'static [u8]) -> Result<(), Error> {
    let (tx, r) = paste(op, path, size);
    // Refused already, nobody takes them: the answer says it.
    let _ = tx.send(Ok(Bytes::from_static(data))).await;
    drop(tx);
    r.await.unwrap()
}

/// Waits until `there` (`test_wait`).
async fn until(what: &str, there: impl Fn() -> bool) {
    let wait = crate::test_wait::Wait::new();
    while !there() {
        wait.check(|| what.into());
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// Killed halfway, a paste leaves nothing under the file's name, only the hidden file, which the
/// grid does not show and `recover` leaves alone; pasted again, the file is there, whole.
#[test]
fn d16d_a_paste_killed_halfway_leaves_no_file_with_its_name() {
    let (dir, op) = folder("killed");
    rt().block_on(async {
        let (tx, writing) = paste(&op, "new.jpg", WHOLE.len() as u64);
        for piece in WHOLE[..2 * PIECE].chunks(PIECE) {
            tx.send(Ok(Bytes::from_static(piece))).await.unwrap();
        }
        // Asked of the file itself: a folder of Windows tells the size of a file still open late.
        let sizes = || std::fs::read_dir(&dir).unwrap().flatten().map(|f| (f.file_name(), std::fs::metadata(f.path()).map_or(0, |m| m.len()))).collect::<Vec<_>>();
        until("half a file", || sizes().iter().any(|(_, n)| *n > 0)).await;
        let seen = sizes();
        assert!(seen.len() == 1 && (1..WHOLE.len() as u64).contains(&seen[0].1), "not half a file: {seen:?}");
        assert!(!dir.join("new.jpg").exists(), "its name on half a file: {:?}", names(&dir));
        writing.abort();
        assert!(writing.await.unwrap_err().is_cancelled());
        let left = names(&dir);
        assert!(left.len() == 1 && crate::trash::is_paste(&left[0]), "{left:?}");

        let listing = op.list("").await.unwrap();
        assert!(listing.files.is_empty() && listing.leftovers.is_empty(), "shown, or taken for the rest of a save");
        let file = source::File { path: left[0].clone(), size: PIECE as u64, modified: String::new() };
        assert!(!op.recover("", &[file], &mut Vec::new()).await, "touched by recover");

        assert_eq!(whole(&op, "new.jpg", WHOLE.len() as u64, WHOLE).await, Ok(()));
        assert!(std::fs::read(dir.join("new.jpg")).unwrap() == WHOLE);
        assert_eq!(names(&dir), [left[0].as_str(), "new.jpg"], "a second hidden file left");
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A name taken before the paste begins, or while the file is written, by a file or by a folder:
/// "already exists", what is there untouched and nothing hidden left. So a copy cut by its reader.
#[test]
fn d16d_a_name_taken_meanwhile_stays_as_it_is() {
    let (dir, op) = folder("taken");
    rt().block_on(async {
        for (n, early) in [("a.jpg", true), ("b.jpg", false)] {
            let (tx, writing) = paste(&op, n, 8);
            if early {
                // Before the first byte: the look at the beginning, or the rename.
                std::fs::write(dir.join(n), b"theirs").unwrap();
            }
            let _ = tx.send(Ok(Bytes::from_static(b"ours"))).await;
            if !early {
                until("the hidden file", || !names(&dir).iter().all(|f| f == "a.jpg")).await;
                std::fs::write(dir.join(n), b"theirs").unwrap();
            }
            let _ = tx.send(Ok(Bytes::from_static(b"ours"))).await;
            drop(tx);
            assert_eq!(writing.await.unwrap(), Err(taken(n)));
            assert_eq!(std::fs::read(dir.join(n)).unwrap(), b"theirs");
        }
        std::fs::create_dir(dir.join("c.jpg")).unwrap();
        assert_eq!(whole(&op, "c.jpg", 4, b"ours").await, Err(taken("c.jpg")));
        assert!(dir.join("c.jpg").is_dir());
        assert!(whole(&op, "short.jpg", 9, b"ours").await.is_err(), "a file shorter than it should");
    });
    assert_eq!(names(&dir), ["a.jpg", "b.jpg", "c.jpg"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A name as long as the disk takes is pasted (the hidden one is cut to fit); a longer one fails at
/// once, before anything is read, and leaves nothing. A name that `opendal` would change is kept
/// (SPZLOC); on Windows, which would change it too, it is an error, though the hidden one is not.
#[test]
fn d16d_long_names_and_blanks() {
    let (dir, op) = folder("names");
    let (longest, longer) = (format!("{}.jpg", "x".repeat(251)), format!("{}.jpg", "x".repeat(252)));
    rt().block_on(async {
        assert_eq!(whole(&op, &longest, 4, b"ours").await, Ok(()));
        let (tx, writing) = paste(&op, &longer, 8);
        assert!(tokio::time::timeout(crate::test_wait::limit(60), writing).await.expect("the whole file waited for").unwrap().is_err());
        drop(tx);
        std::fs::write(dir.join("foto.jpg"), b"another").unwrap();
        assert_eq!(whole(&op, "foto.jpg ", 4, b"ours").await, if cfg!(windows) { Err((source::BAD_NAME, "foto.jpg ".to_string())) } else { Ok(()) });
    });
    let kept: &[&str] = if cfg!(windows) { &["foto.jpg", &longest] } else { &["foto.jpg", "foto.jpg ", &longest] };
    assert_eq!(names(&dir), kept);
    assert_eq!(std::fs::read(dir.join("foto.jpg")).unwrap(), b"another");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The hidden name: hidden, not one `recover` gives back, never twice the same, the file's name in
/// the errors about it. One that only looks like it is not taken for it.
#[test]
fn d16d_the_hidden_name() {
    let long = "è".repeat(120) + ".jpg";
    for own in ["a.jpg", ".hidden", long.as_str()] {
        let (one, two) = (crate::trash::paste_name(&format!("d/{own}")), crate::trash::paste_name(&format!("d/{own}")));
        let name = source::name(&one);
        assert!(one != two && one.starts_with("d/.") && name.len() <= 255, "{one}");
        assert!(crate::trash::is_paste(name) && !source::leftover(name) && !crate::trash::is_part(name));
        let shown = source::saved_image(name);
        assert!(shown == own || (own == long && shown.len() > 200 && own.starts_with(shown)), "{shown}");
    }
    // For FFmpeg, with the extension of the file, however long its name (25/12).
    for (own, ext) in [("v.MP4".to_string(), Some("MP4")), (format!("{}.mkv", "x".repeat(251)), Some("mkv")), (format!("{}.m2ts", "è".repeat(125)), Some("m2ts")), ("no ext".into(), None), ("odd.m:p".into(), None)] {
        assert_eq!(crate::trash::plain_ext(&own), ext, "{own}");
        let hidden = crate::trash::paste_name_ending(&format!("d/{own}"), ext);
        let name = source::name(&hidden);
        assert!(name.len() <= 255 && crate::trash::is_paste(name) && !source::leftover(name), "{name}");
        assert!(ext.is_none_or(|e| name.ends_with(&format!(".{e}"))), "{name}");
        let shown = source::saved_image(name);
        assert!(shown == own || (own.len() > 200 && shown.len() > 200 && own.starts_with(shown)), "{shown}");
    }
    for name in ["a.jpg", ".a.eyecansee-paste-0123abcd.m:p", ".a.eyecansee-paste-0123abcd.", ".a.eyecansee-paste-.mp4", "a.eyecansee-paste-0123abcd", ".a.eyecansee-paste-", ".a.eyecansee-paste-0123abcx", ".a.eyecansee-new"] {
        assert!(!crate::trash::is_paste(name), "{name}");
    }
}

/// On an SFTP server: the name is not there while the file is written, one rename gives it, and
/// a paste killed halfway leaves only the hidden file.
#[test]
fn d16d_sftp_the_name_comes_with_the_whole_file() {
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        let there = world.up();
        let half = || world.up().iter().any(|n| world.wrote(n).is_some_and(|w| w == b"half"));
        for killed in [true, false] {
            let (tx, writing) = paste(&op, "up/new.jpg", 8);
            tx.send(Ok(Bytes::from_static(b"half"))).await.unwrap();
            until("the first half", half).await;
            assert!(!world.up().contains(&"new.jpg".to_string()), "its name on half a file");
            if killed {
                writing.abort();
                let _ = writing.await;
                let left: Vec<String> = world.up().into_iter().filter(|n| !there.contains(n)).collect();
                assert!(left.len() == 1 && crate::trash::is_paste(&left[0]), "{left:?}");
                op.delete(&format!("up/{}", left[0]), Deletion::Permanent).await.unwrap();
                continue;
            }
            tx.send(Ok(Bytes::from_static(b"half"))).await.unwrap();
            drop(tx);
            assert_eq!(writing.await.unwrap(), Ok(()));
        }
        assert_eq!(world.wrote("new.jpg").unwrap(), b"halfhalf");
        assert_eq!(world.up().len(), there.len() + 1, "{:?}", world.up());
        assert_eq!(world.renamed.lock().unwrap().len(), 1);
    });
}

/// On an SFTP server, a name taken before the paste begins, or while the file is written, also
/// where the server renames over a file: "already exists", and nothing hidden left.
#[test]
fn d16d_sftp_a_name_taken_meanwhile_stays_as_it_is() {
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        assert_eq!(whole(&op, "up/a.jpg", 4, b"ours").await, Err(taken("a.jpg")));
        for (n, renames) in [("b.jpg", Renames::Done), ("c.jpg", Renames::Over)] {
            *world.renames.lock().unwrap() = renames;
            let (tx, writing) = paste(&op, &format!("up/{n}"), 8);
            tx.send(Ok(Bytes::from_static(b"ours"))).await.unwrap();
            until("the hidden file", || world.up().iter().any(|f| crate::trash::is_paste(f))).await;
            let theirs = crate::replace::whole(b"theirs".to_vec());
            op.write_chunks_as(&format!("up/{n}"), 6, theirs, true, None).await.unwrap();
            tx.send(Ok(Bytes::from_static(b"ours"))).await.unwrap();
            drop(tx);
            assert_eq!(writing.await.unwrap(), Err(taken(n)));
            assert_eq!(world.wrote(n).unwrap(), b"theirs", "{n}");
        }
        assert!(!world.up().iter().any(|n| crate::trash::is_paste(n)), "{:?}", world.up());
    });
}

/// On an SFTP server, a file that waits for its name (`stage`, `call`): hidden and whole until then; a
/// name taken meanwhile stays as it is, also where the server renames over a file, and the hidden
/// file waits for another one. A name taken before it is written: nothing hidden left.
#[test]
fn sftp_a_file_waits_for_its_name() {
    use crate::replace::{call, stage};
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        assert_eq!(stage(&op, "up/a.jpg", 4, crate::replace::whole(b"ours".to_vec())).await, Err(taken("a.jpg")));
        assert!(!world.up().iter().any(|n| crate::trash::is_paste(n)), "{:?}", world.up());
        *world.renames.lock().unwrap() = Renames::Over;
        let hidden = stage(&op, "up/b.obj", 4, crate::replace::whole(b"ours".to_vec())).await.unwrap().unwrap();
        assert_eq!((world.wrote(source::name(&hidden)).unwrap(), world.wrote("b.obj")), (b"ours".to_vec(), None));
        op.write_chunks_as("up/b.obj", 6, crate::replace::whole(b"theirs".to_vec()), true, None).await.unwrap();
        assert_eq!(call(&op, "up/b.obj", &hidden).await, Err(taken("b.obj")));
        assert_eq!(world.wrote("b.obj").unwrap(), b"theirs");
        call(&op, "up/c.obj", &hidden).await.unwrap();
        assert_eq!(world.wrote("c.obj").unwrap(), b"ours");
        assert!(!world.up().iter().any(|n| crate::trash::is_paste(n)), "{:?}", world.up());
    });
}

/// On an SFTP server, a hidden name that is taken already is not ours: that file stays as it is, and
/// the chunks are given back.
#[test]
fn d16d_sftp_a_hidden_name_taken_is_not_deleted() {
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server.clone());
        op.write_chunks("up/theirs.jpg", 6, crate::replace::whole(b"theirs".to_vec())).await.unwrap();
        let made = server.write_hidden("up/new.jpg", "up/theirs.jpg", crate::replace::whole(b"ours".to_vec()), None).await;
        assert!(matches!(made, Ok(Made::Not(_))));
        assert_eq!(world.wrote("theirs.jpg").unwrap(), b"theirs");
    });
}

/// An SFTP server whose answer to the rename is lost with the connection: the file is there, whole,
/// and the paste says so. One that refuses to rename: the file is copied under its name, all of it
/// also when a phone did not tell its true size, and nothing hidden is left.
#[test]
fn d16d_sftp_a_rename_unanswered_or_refused() {
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        for (n, size, renames) in [("a1.jpg", 4, Renames::Unanswered), ("a2.jpg", 4, Renames::Refused), ("a3.jpg", u32::MAX as u64, Renames::Refused)] {
            *world.renames.lock().unwrap() = renames;
            assert_eq!(whole(&op, &format!("up/{n}"), size, b"ours").await, Ok(()), "{n}");
            assert_eq!(world.wrote(n).unwrap(), b"ours", "{n}");
        }
        assert_eq!(world.up(), ["a.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "full-b.jpg"]);
        let e = whole(&op, "up/full-n.jpg", 4 << 20, &[7; 4 << 20]).await.unwrap_err();
        assert_ne!(e.0, "error-exists", "{e:?}");
        assert_eq!(world.up().len(), 5, "a full server: {:?}", world.up());
    });
}

/// On this computer, a hidden file that cannot be renamed is copied under its name, never over an
/// item there; then it goes.
#[test]
fn d16d_a_hidden_file_that_cannot_be_renamed_is_copied() {
    let (dir, op) = folder("copied");
    let refused = || ("error-detail", "refused, made up".to_string());
    std::fs::write(dir.join("there.jpg"), b"theirs").unwrap();
    rt().block_on(async {
        for (n, expected) in [("new.jpg", Ok(())), ("there.jpg", Err(taken("there.jpg")))] {
            let hidden = crate::trash::paste_name(n);
            std::fs::write(dir.join(&hidden), b"ours").unwrap();
            assert_eq!(copied(&op, n, &hidden, refused(), None).await, expected);
        }
        assert_eq!(copied(&op, "gone.jpg", ".gone", refused(), None).await, Err(refused()), "the first error is the one said");
    });
    assert_eq!(names(&dir), ["new.jpg", "there.jpg"]);
    assert_eq!((std::fs::read(dir.join("new.jpg")).unwrap(), std::fs::read(dir.join("there.jpg")).unwrap()), (b"ours".to_vec(), b"theirs".to_vec()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where the hidden file cannot be made, the file is written under its own name, as before.
#[cfg(target_os = "linux")]
#[test]
fn d16d_without_a_hidden_file_as_before() {
    let (dir, op) = folder("no-hidden");
    rt().block_on(async {
        // A folder that is not there: neither can be made, and the error names the file.
        let e = whole(&op, "gone/new.jpg", 4, b"ours").await.unwrap_err();
        assert_eq!(e.0, "error-detail", "{e:?}");
        let hidden = crate::trash::paste_name("gone/new.jpg");
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(Ok(Bytes::from_static(b"ours"))).unwrap();
        drop(tx);
        let Ok(Made::Not(rx)) = local(&op, "new.jpg", &hidden, 4, rx).await else { panic!("a hidden file in no folder") };
        assert_eq!(named_first(&op, "new.jpg", 4, rx, None).await, Ok(()));
    });
    assert_eq!((names(&dir), std::fs::read(dir.join("new.jpg")).unwrap()), (vec!["new.jpg".to_string()], b"ours".to_vec()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Save as… and Convert (25/12), many at once under the same name: each file has a name of its own
/// and is whole, and nothing hidden is left. A name as long as the disk takes is no trouble.
#[test]
fn new_files_at_once_never_share_a_name() {
    let (dir, op) = folder("at-once");
    let longest = format!("{}.jpg", "x".repeat(251));
    let rt = rt();
    let written: Vec<_> = (1..=4u8)
        .map(|n| {
            let op = op.clone();
            rt.spawn(async move {
                let data = vec![n; PIECE + n as usize];
                let path = match n % 2 {
                    0 => crate::replace::write_beside(&op, "a.jpg", data).await,
                    _ => crate::save_stop::write_free(&op, "a.jpg", data, &Default::default()).await,
                };
                (n, path)
            })
        })
        .collect();
    let mut given = Vec::new();
    for w in written {
        let (n, path) = rt.block_on(w).unwrap();
        let path = path.unwrap();
        assert!(std::fs::read(dir.join(&path)).unwrap() == vec![n; PIECE + n as usize], "{path} is not the file of {n}");
        given.push(path);
    }
    given.sort();
    assert_eq!(given, ["a (2).jpg", "a (3).jpg", "a (4).jpg", "a.jpg"]);
    assert_eq!(names(&dir), given);
    assert_eq!(rt.block_on(crate::replace::write_beside(&op, &longest, b"ours".to_vec())), Ok(longest.clone()));
    assert_eq!(names(&dir).len(), 5);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The file FFmpeg writes (`hold`, `give`): a name taken meanwhile stays as it is and the work
/// waits for another name, renamed or copied; in a folder where hidden files cannot be renamed nor
/// deleted there is none, and new files are written under their own names.
#[test]
fn a_file_of_ffmpeg_waits_for_a_free_name() {
    let (dir, op) = folder("held");
    let refused = || ("error-detail", "refused, made up".to_string());
    rt().block_on(async {
        let hidden = hold(&op, "v.mp4").await.unwrap().unwrap();
        assert!(hidden.ends_with(".mp4") && names(&dir) == [hidden.as_str()], "{:?}", names(&dir));
        std::fs::write(dir.join(&hidden), b"ours").unwrap();
        std::fs::write(dir.join("v.mp4"), b"theirs").unwrap();
        assert_eq!(hold(&op, "v.mp4").await, Err(taken("v.mp4")));
        assert_eq!(give(&op, "v.mp4", &hidden).await, Err(taken("v.mp4")));
        assert_eq!(copy(&op, "v.mp4", &hidden, refused(), None).await, Err(taken("v.mp4")));
        assert_eq!(std::fs::read(dir.join(&hidden)).unwrap(), b"ours", "the work lost");
        assert_eq!(give(&op, "v (2).mp4", &hidden).await, Ok(()));
        assert_eq!(names(&dir), ["v (2).mp4", "v.mp4"]);
        assert_eq!((std::fs::read(dir.join("v.mp4")).unwrap(), std::fs::read(dir.join("v (2).mp4")).unwrap()), (b"theirs".to_vec(), b"ours".to_vec()));
        // Gone before its name is given (another program): an error that names the file alone.
        let e = give(&op, "w.mp4", ".w.mp4.eyecansee-paste-0123abcd.mp4").await.unwrap_err();
        assert!(e.0 == "error-detail" && !e.1.contains("eyecansee-paste"), "{e:?}");

        takes_none(&op, "w.mp4");
        assert_eq!(hold(&op, "w.mp4").await, Ok(None));
        assert_eq!(crate::replace::write_new(&op, "w.mp4", b"ours".to_vec()).await, Ok(()));
        assert_eq!(crate::replace::write_new(&op, "v.mp4", b"ours".to_vec()).await, Err(taken("v.mp4")));
    });
    assert_eq!(names(&dir), ["v (2).mp4", "v.mp4", "w.mp4"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
