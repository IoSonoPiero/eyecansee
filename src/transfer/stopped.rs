//! A paste that stops in order leaves nothing of the file under way (D16D; Piero, 24/12): Cancel, an
//! original that cannot be read to its end, a write refused, a full disk, a name taken before the
//! last rename. On this computer and on an SFTP server, also over a connection that has just
//! dropped. The copy waits half way until the test has done its part (`source::HALF_WAY`): small
//! files, and no race with the disk. What a program killed leaves is in `replace::fresh::tests`.
//! Made-up names and contents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::*;
use crate::sftp::tests::fake;
#[cfg(target_os = "linux")]
use crate::test_skip::limit;

/// What stops the paste, once half a file is there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Cancel,
    /// The original cut short while it is read.
    Read,
    /// The disk or the server refuses the bytes from a point on.
    Write,
    /// Another program makes a file with the name before the rename.
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Copy,
    Move,
    Replace,
    MoveReplace,
    KeepBoth,
    /// A folder new there.
    Folder,
    MoveFolder,
    /// A folder merged into one there, with other files.
    Merge,
}
use How::*;

const FILES: [How; 5] = [Copy, Move, Replace, MoveReplace, KeepBoth];
const ALL: [How; 8] = [Copy, Move, Replace, MoveReplace, KeepBoth, Folder, MoveFolder, Merge];

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// A new folder, never one of another test under way.
fn temp(what: &str) -> PathBuf {
    static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("eyecansee-stopped-{what}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

async fn put(op: &Store, path: &str, data: &[u8]) {
    op.write_chunks(path, data.len() as u64, crate::replace::whole(data.to_vec())).await.unwrap();
}

/// The files below `top`, hidden ones too, with their sizes.
async fn there(op: &Store, top: &str) -> Vec<(String, u64)> {
    let mut all = op.walk(top, &Progress::default()).await.unwrap();
    all.sort();
    all
}

/// The place a paste goes to.
struct Place<'a> {
    op: &'a Store,
    top: &'a str,
    /// The big file's name: a server of the tests refuses the bytes of a "full-…".
    big: &'a str,
    size: u64,
    /// The connection to the server dropped too, as the paste stops.
    cut: bool,
    /// The copy waits half way for the test; if not, `size` must outlast it.
    waits: bool,
    /// Done once the original is made, before the paste.
    begin: fn(),
}

/// Waits for a part of the big file under its hidden name, not of the small one of a folder, which
/// goes first.
async fn half_there(place: &Place<'_>) {
    let wait = crate::test_wait::Wait::within(60);
    let hidden = format!(".{}", place.big.trim_end_matches(".jpg"));
    // Asked of the file itself: a folder of Windows tells the size of a file still open late.
    let size = |n: &str, listed: u64| place.op.local_file(n).map_or(listed, |f| std::fs::metadata(f).map_or(0, |m| m.len()));
    let half = |(n, listed): &(String, u64)| crate::source::name(n).starts_with(&hidden) && n.contains(".eyecansee-") && size(n, *listed) > 0;
    while !place.op.walk(place.top, &Progress::default()).await.is_ok_and(|all| all.iter().any(half)) {
        wait.check(|| format!("a part of {hidden:?}"));
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
}

/// One paste stopped, and what must be true then.
async fn stopped(place: &Place<'_>, stop: Stop, how: How) {
    let Place { op, top, big, size, cut, waits, begin } = *place;
    let what = format!("{how:?} stopped by {stop:?}, connection dropped: {cut}");
    let from = temp("from");
    std::fs::create_dir(from.join("f")).unwrap();
    let folder = matches!(how, Folder | MoveFolder | Merge);
    let (src, dest) = if folder { (format!("f/{big}"), format!("{top}f/{big}")) } else { (big.to_string(), format!("{top}{big}")) };
    // Its bytes are zeros: nothing of it is on the disk of the tests.
    std::fs::File::create(from.join(&src)).unwrap().set_len(size).unwrap();
    std::fs::write(from.join("f/1.jpg"), "small").unwrap();
    if matches!(how, Replace | MoveReplace | KeepBoth) {
        put(op, &dest, b"theirs").await;
    }
    if how == Merge {
        op.create_dir(&format!("{top}f/")).await.unwrap();
        put(op, &format!("{top}f/other.jpg"), b"theirs").await;
    }
    let before = there(op, top).await;
    let item = if folder { "f/".to_string() } else { src.clone() };
    let choices = HashMap::from([(item.clone(), if how == KeepBoth { Choice::KeepBoth } else { Choice::Replace })]);
    let clip = Clip { op: store(&from), base: "test-stopped-a://".into(), paths: vec![item], cut: matches!(how, Move | MoveReplace | MoveFolder), text: String::new() };
    let p = Progress::default();
    let go = std::sync::Arc::new(tokio::sync::Semaphore::new(if waits { 0 } else { 1 }));
    let halfway = async {
        if stop == Stop::Write {
            return std::future::pending().await;
        }
        half_there(place).await;
        match stop {
            Stop::Cancel => p.cancel.store(true, Ordering::Relaxed),
            Stop::Read => std::fs::OpenOptions::new().write(true).open(from.join(&src)).unwrap().set_len(1).unwrap(),
            Stop::Taken => put(op, &dest, b"another").await,
            Stop::Write => {}
        }
        if let (true, Store::Sftp(server)) = (cut, op) {
            fake::cut(server).await;
        }
        go.close();
    };
    begin();
    // On the heap: together they are large for the stack of a test.
    let (mut halfway, mut pasting) = (Box::pin(halfway), Box::pin(crate::source::HALF_WAY.scope(go.clone(), run(&clip, op, "test-stopped-b://", top, &choices, &p))));
    let (gone, r) = tokio::select! {
        () = &mut halfway => pasting.await,
        r = &mut pasting => {
            assert_eq!(stop, Stop::Write, "{what}: ended before it was stopped: {r:?}");
            r
        }
    };
    // A file not read is left out, and the paste goes on.
    let failed = p.failed.lock().unwrap().clone();
    assert!(if stop == Stop::Read { r.is_ok() && !failed.is_empty() } else { r.is_err() }, "{what}: {r:?}, {failed:?}");
    assert!(gone.is_empty(), "{what}: {gone:?} gone");
    if stop == Stop::Cancel {
        assert!(p.done.load(Ordering::Relaxed) < size, "{what}: cancelled too late");
    }
    let said = format!("{r:?} {failed:?}");
    assert!(!said.contains("eyecansee-paste"), "{what}: the hidden name said: {said}");
    let len = std::fs::metadata(from.join(&src)).unwrap().len();
    assert_eq!(len, if stop == Stop::Read { 1 } else { size }, "{what}: the original");
    // Only a move that went on without the file not read takes the other one, whole there.
    let moved = how == MoveFolder && stop == Stop::Read;
    let kept = std::fs::read_to_string(from.join("f/1.jpg")).ok();
    assert_eq!(kept.as_deref(), if moved { None } else { Some("small") }, "{what}: the small original");
    if moved {
        assert_eq!(op.read(&format!("{top}f/1.jpg")).await.unwrap(), b"small", "{what}: moved, not whole there");
    }

    // What was there is as it was; the only new ones are a folder, its small file copied whole, and
    // the file of the other program.
    let after = there(op, top).await;
    assert!(!after.iter().any(|(n, _)| n.contains(".eyecansee-")), "{what}: a hidden file left: {after:?}");
    assert!(before.iter().all(|b| after.contains(b)), "{what}: {before:?}, then {after:?}");
    let mut allowed = vec![(format!("{top}f/"), 0), (format!("{top}f/1.jpg"), 5)];
    if stop == Stop::Taken {
        allowed.push((dest.clone(), 7));
        assert_eq!(op.read(&dest).await.unwrap(), b"another", "{what}");
    }
    assert!(after.iter().all(|a| before.contains(a) || allowed.contains(a)), "{what}: {before:?}, then {after:?}");
    if matches!(how, Replace | MoveReplace | KeepBoth) {
        assert_eq!(op.read(&dest).await.unwrap(), b"theirs", "{what}: the file there");
    }
    for name in if folder { vec!["f/"] } else { vec![big] } {
        let _ = op.delete(&format!("{top}{name}"), crate::source::Deletion::Permanent).await;
    }
    std::fs::remove_dir_all(&from).unwrap();
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// On this computer, with a big file of `size`: Cancel, an original cut short, a name taken before
/// the rename.
fn stopped_here(size: u64, waits: bool) {
    let dir = temp("here");
    let op = store(&dir);
    let place = Place { op: &op, top: "", big: "big.jpg", size, cut: false, waits, begin: || {} };
    rt().block_on(async {
        for how in ALL {
            stopped(&place, Stop::Cancel, how).await;
            stopped(&place, Stop::Read, how).await;
        }
        for how in [Copy, Move, Folder, MoveFolder, Merge] {
            stopped(&place, Stop::Taken, how).await;
        }
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn d16d_stopped_in_order_nothing_is_left_here() {
    stopped_here(3 << 20, true);
}

/// The same with nothing that waits: a file large enough to be stopped while the disk writes it.
#[test]
#[ignore = "writes many files of 512 MB: TMPDIR on a real disk"]
fn d16d_stopped_here_live() {
    stopped_here(512 << 20, false);
}

/// A write refused halfway, by a limit on the size of the files of this process (a process of its
/// own): the system's own error, as that of a full disk (`d16d_a_full_disk_live`).
#[cfg(target_os = "linux")]
#[test]
fn d16d_a_write_refused_leaves_nothing_here() {
    if crate::audit_family_1::own_folder("transfer::stopped::d16d_a_write_refused_leaves_nothing_here") {
        return;
    }
    let dir = temp("refused");
    let op = store(&dir);
    // The original is longer than that, made before (`set_len` is a write too).
    let place = Place { op: &op, top: "", big: "big.jpg", size: 16 << 20, cut: false, waits: false, begin: || limit(3 << 20) };
    rt().block_on(async {
        for how in ALL {
            stopped(&place, Stop::Write, how).await;
            limit(libc::RLIM_INFINITY);
        }
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A real disk that fills up, of 8 MB, in a namespace of its own:
/// `unshare --user --map-root-user --mount <test program> --ignored --exact <this test>`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "mounts a made-up disk: run inside unshare"]
fn d16d_a_full_disk_live() {
    let dir = temp("full");
    crate::test_live::own_mounts();
    let mounted = std::process::Command::new("mount").args(["-t", "tmpfs", "-o", "size=8m", "made-up"]).arg(&dir).status().unwrap();
    assert!(mounted.success(), "inside unshare?");
    let op = store(&dir);
    let place = Place { op: &op, top: "", big: "big.jpg", size: 64 << 20, cut: false, waits: false, begin: || {} };
    rt().block_on(async {
        for how in ALL {
            stopped(&place, Stop::Write, how).await;
        }
    });
    assert!(std::process::Command::new("umount").arg(&dir).status().unwrap().success());
}

/// A paste of a big photo of `size` over the one of a folder where no file can be made (SOSCHI,
/// Piero, 25/12), stopped by `stop`: the file there stays whole, itself, as it was, and nothing is
/// left on this computer of the new one. `begin`: done once everything is made, before the paste.
#[cfg(unix)]
fn stopped_closed(dir: &Path, stop: Stop, how: How, size: u64, begin: fn()) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let what = format!("{how:?} stopped by {stop:?} in a closed folder");
    let (closed, from) = (dir.join("closed"), temp("from"));
    std::fs::create_dir(&closed).unwrap();
    // Made up: 5 MB, each part unlike the others.
    let theirs: Vec<u8> = (0..5u32 << 18).flat_map(u32::to_le_bytes).collect();
    let photo = closed.join("big.jpg");
    std::fs::write(&photo, &theirs).unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    crate::source::set_modified(&photo, old).unwrap();
    std::fs::set_permissions(&photo, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::File::create(from.join("big.jpg")).unwrap().set_len(size).unwrap();
    let mode = |m| std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let is = || std::fs::metadata(&photo).map(|m| (m.ino(), m.mode(), m.uid(), m.gid(), m.modified().unwrap())).unwrap();
    let before = is();
    let clip = Clip { op: store(&from), base: "test-stopped-a://".into(), paths: vec!["big.jpg".into()], cut: how == MoveReplace, text: String::new() };
    let choices = HashMap::from([("big.jpg".to_string(), Choice::Replace)]);
    let (p, op) = (Progress::default(), store(&closed));
    let go = std::sync::Arc::new(tokio::sync::Semaphore::new(if stop == Stop::Write { 1 } else { 0 }));
    let halfway = async {
        if stop == Stop::Write {
            return;
        }
        // The copy waits after its second piece.
        let wait = crate::test_wait::Wait::new();
        while p.done.load(Ordering::Relaxed) == 0 {
            wait.check(|| "a part of the photo read".into());
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        match stop {
            Stop::Cancel => p.cancel.store(true, Ordering::Relaxed),
            _ => std::fs::OpenOptions::new().write(true).open(from.join("big.jpg")).unwrap().set_len(1).unwrap(),
        }
        go.close();
    };
    begin();
    let ((gone, r), ()) = rt().block_on(async { tokio::join!(Box::pin(crate::source::HALF_WAY.scope(go.clone(), run(&clip, &op, "test-stopped-b://", "", &choices, &p))), halfway) });
    let failed = p.failed.lock().unwrap().clone();
    assert!(if stop == Stop::Read { r.is_ok() && !failed.is_empty() } else { r.is_err() }, "{what}: {r:?}, {failed:?}");
    assert!(gone.is_empty() && from.join("big.jpg").exists(), "{what}: the original gone");
    let now = std::fs::read(&photo).unwrap();
    assert!(now == theirs, "{what}: the file there has {} bytes, not its {}", now.len(), theirs.len());
    assert_eq!(is(), before, "{what}: the file there");
    assert_eq!(std::fs::read_dir(&closed).unwrap().count(), 1, "{what}");
    assert_eq!(through_pc::staged_here(), 0, "{what}: left on this computer");
    mode(0o755);
    std::fs::remove_dir_all(&closed).unwrap();
    std::fs::remove_dir_all(&from).unwrap();
}

/// Cancel half way.
#[cfg(unix)]
#[test]
fn soschi_a_paste_stopped_leaves_the_file_of_a_closed_folder() {
    if crate::audit_family_1::own_folder("transfer::stopped::soschi_a_paste_stopped_leaves_the_file_of_a_closed_folder") {
        return;
    }
    crate::test_skip::as_a_user();
    let dir = temp("closed");
    for how in [Replace, MoveReplace] {
        stopped_closed(&dir, Stop::Cancel, how, 3 << 20, || {});
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An original that cannot be read to its end.
#[cfg(unix)]
#[test]
fn soschi_an_original_cut_short_leaves_the_file_of_a_closed_folder() {
    if crate::audit_family_1::own_folder("transfer::stopped::soschi_an_original_cut_short_leaves_the_file_of_a_closed_folder") {
        return;
    }
    crate::test_skip::as_a_user();
    let dir = temp("closed");
    for how in [Replace, MoveReplace] {
        stopped_closed(&dir, Stop::Read, how, 3 << 20, || {});
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A write refused half way, as in `d16d_a_write_refused_leaves_nothing_here`.
#[cfg(target_os = "linux")]
#[test]
fn soschi_a_write_refused_leaves_the_file_of_a_closed_folder() {
    if crate::audit_family_1::own_folder("transfer::stopped::soschi_a_write_refused_leaves_the_file_of_a_closed_folder") {
        return;
    }
    crate::test_skip::as_a_user();
    let dir = temp("closed-refused");
    for how in [Replace, MoveReplace] {
        stopped_closed(&dir, Stop::Write, how, 16 << 20, || limit(3 << 20));
        limit(libc::RLIM_INFINITY);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The disk of the closed folder gone while the new photo is written into the one there: the message at
/// the end, and what its Copy copies, tell the folder where a whole copy of that one is, and it is
/// there. The original of a move stays.
#[cfg(target_os = "linux")]
#[test]
fn soschi_a_disk_gone_the_message_says_where_the_copy_is() {
    use std::os::unix::fs::PermissionsExt;
    if crate::audit_family_1::own_folder("transfer::stopped::soschi_a_disk_gone_the_message_says_where_the_copy_is") {
        return;
    }
    crate::test_skip::as_a_user();
    let (closed, from) = (temp("closed-gone"), temp("from-gone"));
    let photo = closed.join("big.jpg");
    std::fs::write(from.join("big.jpg"), b"ours").unwrap();
    std::fs::write(&photo, b"theirs, made up").unwrap();
    let mode = |m| std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let op = store(&closed);
    // As the paste gives it: the links of its folder resolved.
    crate::replace::unplug(&op.local_file("big.jpg").unwrap());
    let i18n = crate::i18n::I18n::new("en");
    for (cut, own) in [(false, "big.jpg"), (true, "big (2).jpg")] {
        std::fs::write(&photo, b"theirs, made up").unwrap();
        let clip = Clip { op: store(&from), base: "test-gone-a://".into(), paths: vec!["big.jpg".into()], cut, text: String::new() };
        let p = Progress::default();
        let (gone, r) = rt().block_on(run(&clip, &op, "test-gone-b://", "", &HashMap::from([("big.jpg".to_string(), Choice::Replace)]), &p));
        let part = crate::transfer_end::quiet_copy(&i18n, cut, ["Made-up", "/made-up/"], &r, &p);
        let copy = crate::kept::dir().unwrap().with_file_name("recovered").join(own);
        for text in [&part.copy, &crate::save_dialogs::plain(&part.text)] {
            assert!(text.contains(&*copy.to_string_lossy()), "{text}");
        }
        assert_eq!(std::fs::read(&copy).unwrap(), b"theirs, made up");
        assert!(gone.is_empty() && from.join("big.jpg").exists(), "the original gone");
    }
    mode(0o755);
    std::fs::remove_dir_all(&closed).unwrap();
    std::fs::remove_dir_all(&from).unwrap();
}

/// A real disk that fills up while the new photo is written into the one there, as
/// `d16d_a_full_disk_live`, run the same way.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "mounts a made-up disk: run inside unshare"]
fn soschi_a_full_disk_live() {
    let dir = temp("closed-full");
    crate::test_live::own_mounts();
    let mounted = std::process::Command::new("mount").args(["-t", "tmpfs", "-o", "size=8m", "made-up"]).arg(&dir).status().unwrap();
    assert!(mounted.success(), "inside unshare?");
    crate::test_skip::as_a_user();
    for how in [Replace, MoveReplace] {
        stopped_closed(&dir, Stop::Write, how, 64 << 20, || {});
    }
    assert!(std::process::Command::new("umount").arg(&dir).status().unwrap().success());
}

/// On an SFTP server, also with the connection dropped as the paste stops: what was written goes
/// over a new one.
#[test]
fn d16d_stopped_in_order_nothing_is_left_on_a_server() {
    rt().block_on(async {
        let (server, _world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        for cut in [false, true] {
            let place = Place { op: &op, top: "up/", big: "slow-big.jpg", size: 3 << 20, cut, waits: true, begin: || {} };
            for how in FILES {
                stopped(&place, Stop::Cancel, how).await;
                stopped(&place, Stop::Read, how).await;
            }
            for how in [Copy, Move] {
                stopped(&place, Stop::Taken, how).await;
            }
        }
        let place = Place { op: &op, top: "up/", big: "full-big.jpg", size: 24 << 20, cut: false, waits: false, begin: || {} };
        for how in FILES {
            stopped(&place, Stop::Write, how).await;
        }
    });
}

/// The connection dropped just as the server made the hidden file: it is found again, and the paste
/// goes on with it.
#[test]
fn d16d_the_hidden_file_made_and_not_answered_is_not_left() {
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        let before = world.up().len();
        world.lose_open.store(true, Ordering::Relaxed);
        let written = crate::replace::write_replacing(&op, "up/new.jpg", 4, crate::replace::whole(b"ours".to_vec()), Some(false), None, None).await;
        assert!(written.is_ok(), "{:?}", written.err());
        assert_eq!(world.wrote("new.jpg").unwrap(), b"ours");
        assert_eq!(world.up().len(), before + 1, "{:?}", world.up());
        assert_eq!(world.renamed.lock().unwrap().len(), 1, "written under its own name");
    });
}

/// The same on a real server, folders too, in a new folder that is deleted.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test --release d16d_stopped_server_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn d16d_stopped_server_live() {
    rt().block_on(async {
        let (op, home, _) = crate::kept::tests::server("EYECANSEE_SFTP").await;
        let top = format!("{home}eyecansee-stopped-{}/", std::process::id());
        crate::test_live::in_a_folder(&op, &top, async {
            for cut in [false, true] {
                let place = Place { op: &op, top: &top, big: "big.jpg", size: 96 << 20, cut, waits: false, begin: || {} };
                for how in ALL {
                    for stop in [Stop::Cancel, Stop::Read] {
                        stopped(&place, stop, how).await;
                        println!("{how:?}, {stop:?}, connection dropped {cut}: nothing left");
                    }
                }
                // The other program's file goes over the same connection: with 96 MB going up before it,
                // it waited behind them, up to the silence that gives a connection up (25/12). Here the
                // copy waits half way instead.
                let place = Place { size: 3 << 20, waits: true, ..place };
                for how in [Copy, MoveFolder] {
                    stopped(&place, Stop::Taken, how).await;
                    println!("{how:?}, name taken, connection dropped {cut}: nothing left");
                }
            }
        })
        .await;
    });
}
