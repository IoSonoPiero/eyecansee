//! `before_going` for real: the time a move takes with the last look at each original, and moves
//! from and to a phone and under gvfs. Made-up contents, in new folders that are deleted.

use std::time::{Duration, Instant};

use super::*;
use crate::source::Deletion;
use crate::transfer::last_look::{AHEAD, ASKED, NEVER, SIZES};

/// `paths` moved from `op` into `to`.
async fn moved(op: &Store, base: &str, paths: &[String], (to, to_base, dir): (&Store, &str, &str), choices: &HashMap<String, Choice>) -> (Result<(), Error>, Progress, Duration) {
    let clip = Clip { op: op.clone(), base: base.into(), paths: paths.to_vec(), cut: true, text: String::new() };
    let (p, start) = (Progress::default(), Instant::now());
    let (_, r) = run(&clip, to, to_base, dir, choices, &p).await;
    (r, p, start.elapsed())
}

/// The time of moving `SPB_FILES` (300) files of `SPB_SIZE` (20000) bytes from a real server to this
/// computer, a folder and files chosen one by one: the originals not looked at, as before D330,
/// looked at for their sizes, and for their dates too (D334), `SPB_ROUNDS` (3) times in turn.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/` or `EYECANSEE_FTP=ftp://…`
/// `cargo test spb_move_speed_live -- --ignored --nocapture`
#[test]
#[ignore = "a measure, needs a real server: EYECANSEE_SFTP or EYECANSEE_FTP"]
fn spb_move_speed_live() {
    use futures_util::StreamExt;
    let number = |var: &str, usual: usize| std::env::var(var).map_or(usual, |s| s.parse().unwrap());
    let (files, rounds, size) = (number("SPB_FILES", 300), number("SPB_ROUNDS", 3), number("SPB_SIZE", 20_000));
    let var = if std::env::var("EYECANSEE_SFTP").is_ok() { "EYECANSEE_SFTP" } else { "EYECANSEE_FTP" };
    let d = Folders::new("speed");
    let mut took: HashMap<(bool, usize), Vec<f64>> = HashMap::new();
    let ways = [(NEVER, "not looked at"), (SIZES, "their sizes"), (AHEAD, "their sizes and dates")];
    rt().block_on(async {
        let (op, home, _) = crate::kept::tests::server(var).await;
        let top = format!("{home}eyecansee-spb-{}/", std::process::id());
        op.create_dir(&top).await.unwrap();
        for round in 0..rounds {
            for i in 0..6 {
                let ((way, _), whole) = (ways[(i + round) % 3], i < 3);
                let from = format!("{top}{round}-{i}/");
                op.create_dir(&from).await.unwrap();
                let paths: Vec<String> = (0..files).map(|n| format!("{from}{n:04}.jpg")).collect();
                let made: Vec<_> = futures_util::stream::iter(&paths).map(|f| op.write_chunks(f, size as u64, crate::replace::whole(vec![7; size]))).buffer_unordered(4).collect().await;
                let made = made.into_iter().find_map(Result::err);
                let to = format!("to/{round}-{i}");
                std::fs::create_dir_all(d.0.join(&to)).unwrap();
                ASKED.store(way, Ordering::Relaxed);
                let paths = if whole { vec![from.clone()] } else { paths };
                let (r, p, time) = moved(&op, "test-spb://", &paths, (&d.store(&to), "test-local://", ""), &HashMap::new()).await;
                ASKED.store(AHEAD, Ordering::Relaxed);
                // A server that went silent meanwhile: not a measure, and an original it did not
                // tell of has to stay.
                let clean = made.is_none() && r.is_ok() && p.files.load(Ordering::Relaxed) == files && p.kept.load(Ordering::Relaxed) == 0;
                println!("folder {whole}, way {way}: {time:.1?}{}", if clean { String::new() } else { format!(", left out: {made:?}, {r:?}, {:?}, kept {:?}", not_read(&p), p.kept) });
                if clean {
                    took.entry((whole, way)).or_default().push(time.as_secs_f64());
                }
            }
        }
        op.delete(&top, Deletion::Permanent).await.unwrap();
        println!("{top:?} deleted: {}", !op.exists(top.trim_end_matches('/')).await);
    });
    for whole in [true, false] {
        println!("{var}, {files} files of {size} bytes, {}:", if whole { "their folder" } else { "one by one" });
        let mean = |way| took[&(whole, way)].iter().sum::<f64>() / took[&(whole, way)].len() as f64;
        for (way, what) in ways {
            println!("  {what}: {:.1?} s, mean {:.2} s ({:+.1}%)", took[&(whole, way)], mean(way), (mean(way) / mean(NEVER) - 1.0) * 100.0);
        }
    }
}

/// On the phone, in a new folder `EyeCanSee-spb/` of its first storage, deleted at the end. Inside
/// the phone: a photo moved to another folder, and a folder moved into one there with a file of the
/// same name. From the phone to this computer: a file written longer by the phone itself (`adb`)
/// once it was copied stays there, the others go.
/// `EYECANSEE_MTP=<serial> cargo test spb_phone_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>, and adb"]
fn spb_phone_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let d = Folders::new("phone-live");
    rt().block_on(async {
        let phone = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let storage = phone.list("").await.unwrap().dirs[0].clone();
        let top = format!("{storage}EyeCanSee-spb/");
        assert!(!phone.exists(&top).await, "{top} already exists");
        let base = format!("mtp://{serial}/");
        let put = async |path: &str, data: &[u8]| phone.write_chunks(&format!("{top}{path}"), data.len() as u64, crate::replace::whole(data.to_vec())).await.unwrap();
        let read = async |path: &str| phone.read(&format!("{top}{path}")).await.ok().map(|b| b.to_vec());
        for dir in ["", "one/", "two/", "f/", "two/f/", "pc/"] {
            phone.create_dir(&format!("{top}{dir}")).await.unwrap();
        }
        let long = vec![7; 20 << 20];
        for (path, data) in [("one/a.jpg", &b"photo"[..]), ("f/b.jpg", b"new"), ("f/c.jpg", b"third"), ("two/f/b.jpg", b"the old one"), ("pc/a.jpg", b"photo"), ("pc/b.mp4", &long)] {
            put(path, data).await;
        }
        let two = format!("{top}two/");
        let inside = moved(&phone, &base, &[format!("{top}one/a.jpg")], (&phone, &base, &two), &HashMap::new()).await;
        let merged = moved(&phone, &base, &[format!("{top}f/")], (&phone, &base, &two), &HashMap::from([(format!("{top}f/"), Choice::Replace)])).await;
        println!("inside: {:?}, {:?} not read; merged: {:?}, {:?} not read", inside.0, not_read(&inside.1), merged.0, not_read(&merged.1));
        let there = [read("two/a.jpg").await, read("two/f/b.jpg").await, read("two/f/c.jpg").await];
        let left = (phone.exists(&format!("{top}one/a.jpg")).await, phone.exists(&format!("{top}f")).await);

        let grow = || {
            let more = "printf ', more' >> /sdcard/EyeCanSee-spb/pc/a.jpg";
            assert!(std::process::Command::new("adb").args(["-s", &serial, "shell", more]).status().expect("adb").success());
        };
        let (_, r, p) = pasted(phone.clone(), &d.store("to"), &[&format!("{top}pc/")], true, |p| p.files.load(Ordering::Relaxed) >= 1, grow).await;
        let grown = read("pc/a.jpg").await;
        let video = phone.exists(&format!("{top}pc/b.mp4")).await;
        phone.delete(&top, Deletion::Permanent).await.unwrap();
        println!("to the computer: {r:?}, not read {:?}; here {:?}; {top:?} deleted: {}", not_read(&p), d.names("to/pc"), !phone.exists(top.trim_end_matches('/')).await);
        assert_eq!((inside.0, merged.0, left), (Ok(()), Ok(()), (false, false)));
        assert_eq!(there.map(|t| t.map(|t| String::from_utf8(t).unwrap())), ["photo", "new", "third"].map(|t| Some(t.to_string())));
        assert_eq!((r, not_read(&p)), (Ok(()), vec![(format!("{top}pc/a.jpg"), GREW)]));
        assert_eq!((grown.as_deref(), video, d.names("to/pc")), (Some(&b"photo, more"[..]), false, vec!["b.mp4".to_string()]));
    });
}

/// To a folder mounted by gvfs and back, of a server or of a phone: whole both ways, the originals
/// gone; then a file written longer there once it was copied stays. A new folder, deleted.
/// `EYECANSEE_GVFS_DIR=<a folder under /run/user/<uid>/gvfs/> cargo test spb_gvfs_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a folder on a gvfs mount, of a phone or a server: EYECANSEE_GVFS_DIR"]
fn spb_gvfs_live() {
    let d = Folders::new("gvfs-ways");
    let there = Folders(PathBuf::from(std::env::var("EYECANSEE_GVFS_DIR").expect("EYECANSEE_GVFS_DIR")).join(format!("eyecansee-spb-{}", std::process::id())));
    std::fs::create_dir(&there.0).unwrap();
    // Under what gvfs asks at once: an SFTP server was seen to drop its connection over 256 KB.
    let data: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
    let names = ["a.jpg", "b.mp4"];
    d.write("from/a.jpg", b"photo");
    d.write("from/b.mp4", &data);
    let op = store(&there.0);
    let quiet = |_: &Progress| true;
    let (_, r, p) = rt().block_on(pasted(d.store("from"), &op, &names, true, quiet, || {}));
    let mut held = there.names("");
    held.sort();
    println!("there: {r:?}, not read {:?}, {held:?}; left here {:?}", not_read(&p), d.names("from"));
    assert_eq!((r, held, d.names("from")), (Ok(()), names.map(String::from).to_vec(), vec!["f".to_string()]));
    assert!(there.text("a.jpg").as_deref() == Some("photo") && there.read("b.mp4") == Some(data.clone()));

    let after = |p: &Progress| p.files.load(Ordering::Relaxed) >= 1;
    // Written anew: gvfs does not write at the end of a file everywhere (a phone).
    let grow = || there.write("a.jpg", b"photo, more");
    let (_, r, p) = rt().block_on(pasted(op, &d.store("to"), &names, true, after, grow));
    println!("back: {r:?}, not read {:?}, kept {:?}; here {:?}, there {:?}", not_read(&p), p.kept, d.names("to"), there.names(""));
    assert_eq!((r, there.names("")), (Ok(()), vec!["a.jpg".to_string()]));
    assert!(there.text("a.jpg").as_deref() == Some("photo, more") && d.read("to/b.mp4") == Some(data));
}
