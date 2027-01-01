//! A file saved over itself keeps who may read it and what else is not content, and its new version is open to nobody
//! else, not even while it is written under its hidden name (audit 0.80.0, N01.1).

use std::path::{Path, PathBuf};

use super::seen::{Seen, meanwhile};
use super::*;
use crate::source::Deletion;

/// Not pictures: only their bytes count here.
const BEFORE: &[u8] = b"made up: the photo";
const MADE: &[u8] = b"made up: the photo turned";

fn folder(name: &str) -> (PathBuf, Store, tokio::runtime::Runtime) {
    let dir = std::env::temp_dir().join(format!("eyecansee-private-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, op, tokio::runtime::Runtime::new().unwrap())
}

/// Every way a file of this computer is saved over (`swap`).
const WAYS: [&str; 5] = ["seen", "with_file", "written", "pdf", "checked"];

/// `path` saved over with `MADE`, by `way`.
async fn saved(op: &Store, way: &str, path: &str, how: Deletion) {
    save(op, way, path, how).await.unwrap_or_else(|e| panic!("{way}, {how:?}: {e:?}"));
}

/// `saved`, with what the save says.
async fn save(op: &Store, way: &str, path: &str, how: Deletion) -> Result<(), (&'static str, String)> {
    let seen = Seen::of(op, path).await;
    match way {
        "seen" => Box::pin(replace_seen(op, path, MADE.to_vec(), how, false, Some(&seen))).await,
        "with_file" => {
            let file = std::env::temp_dir().join(format!("eyecansee-private-from-{path}-{}", std::process::id()));
            std::fs::write(&file, MADE).unwrap();
            let r = Box::pin(replace_with_file(op, path, &file, how, &seen)).await;
            std::fs::remove_file(&file).unwrap();
            r
        }
        "written" => Box::pin(replace_written(op, path, |to| async move { std::fs::write(to, MADE).map_err(|e| ("error-detail", e.to_string())) }, how, &seen)).await,
        "pdf" => Box::pin(replace_pdf(op, path, MADE.into(), how, std::sync::Arc::new(|_| Ok(())))).await.map(drop),
        _ => Box::pin(replace_checked(op, path, MADE.into(), how)).await,
    }
}

/// The new version of `file`, under its hidden name.
fn hidden(file: &Path) -> PathBuf {
    file.with_file_name(source::save_names(&file.file_name().unwrap().to_string_lossy()).0)
}

#[cfg(target_os = "linux")]
pub(crate) mod linux {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub(crate) fn mode(file: &Path) -> u32 {
        std::fs::metadata(file).unwrap().permissions().mode() & 0o7777
    }

    fn c(s: &str) -> std::ffi::CString {
        std::ffi::CString::new(s).unwrap()
    }

    /// The made-up attribute of `file` ("" without one).
    pub(crate) fn attribute(file: &Path) -> String {
        let mut buf = [0u8; 16];
        // SAFETY: two C strings ending in a zero, and a buffer of the length given.
        let n = unsafe { libc::getxattr(c(file.to_str().unwrap()).as_ptr(), c("user.eyecansee").as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
        String::from_utf8_lossy(&buf[..n.max(0) as usize]).into_owned()
    }

    /// `file` that only its owner can read, with a made-up attribute where the disk takes one: what it has then.
    pub(crate) fn private(file: &Path) -> (u32, String) {
        std::fs::write(file, BEFORE).unwrap();
        assert_ne!(mode(file), 0o600, "any new file is private here: this proves nothing");
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
        // SAFETY: two C strings ending in a zero, and four bytes.
        unsafe { libc::setxattr(c(file.to_str().unwrap()).as_ptr(), c("user.eyecansee").as_ptr(), b"kept".as_ptr().cast(), 4, 0) };
        (0o600, attribute(file))
    }

    /// Saved in every way, a photo, a video or a PDF only its owner could read came out with the permissions of any new
    /// file, readable by others, and without its attributes. One left hidden there by a save cut short is not written into.
    #[test]
    fn a_file_saved_keeps_its_permissions() {
        let (dir, op, rt) = folder("keeps");
        let mut wrong = Vec::new();
        for way in WAYS {
            for how in [Deletion::TrashFolder, Deletion::Permanent] {
                let name = format!("private-{way}-{how:?}.jpg");
                let file = dir.join(&name);
                let own = private(&file);
                std::fs::write(hidden(&file), b"made up: left there").unwrap();
                let (tx, rx) = std::sync::mpsc::channel();
                let new = hidden(&file);
                meanwhile::once(&name, move || tx.send(mode(&new)).unwrap());
                rt.block_on(saved(&op, way, &name, how));
                assert_eq!(std::fs::read(&file).unwrap(), MADE, "{name}");
                let now = (rx.recv().unwrap(), mode(&file), attribute(&file));
                if now != (own.0, own.0, own.1.clone()) {
                    wrong.push(format!("{name}: whole and still hidden {:o}, then {:o} {:?}; it was {:o} {:?}", now.0, now.1, now.2, own.0, own.1));
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// While it is written too: half of it there, under its hidden name.
    #[test]
    fn half_written_it_is_open_to_nobody_else() {
        let (dir, op, rt) = folder("half");
        let file = dir.join("half.jpg");
        private(&file);
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let op: &'static Store = Box::leak(Box::new(op));
        let saving = rt.spawn(async move { swap(op, "half.jpg", |new| async move { op.write_chunks(&new, 6, rx).await }, None, Deletion::Permanent, false, None).await.map(drop) });
        for piece in [&b"ne"[..], b"we"] {
            rt.block_on(tx.send(Ok(bytes::Bytes::from_static(piece)))).unwrap();
        }
        let new = hidden(&file);
        crate::test_wait::Wait::new().until("a piece written", || std::fs::metadata(&new).is_ok_and(|m| m.len() > 0));
        let meanwhile = mode(&new);
        rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"st")))).unwrap();
        drop(tx);
        rt.block_on(saving).unwrap().unwrap();
        let (bytes, now) = (std::fs::read(&file).unwrap(), mode(&file));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((format!("{meanwhile:o}"), format!("{now:o}"), bytes), ("600".into(), "600".into(), b"newest".to_vec()));
    }

    /// A write that fails before its first byte leaves neither the hidden file made for it nor a change in the original.
    #[test]
    fn a_write_refused_leaves_nothing() {
        let (dir, op, rt) = folder("refused");
        let file = dir.join("refused.jpg");
        let own = private(&file);
        let r = rt.block_on(swap(&op, "refused.jpg", |_| async { Err(("error-detail", "made up".to_string())) }, None, Deletion::Permanent, false, None));
        assert_eq!(r.map(drop), Err(("error-detail", "made up".to_string())));
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        let now = (std::fs::read(&file).unwrap(), (mode(&file), attribute(&file)));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((left, now), (vec!["refused.jpg".into()], (BEFORE.to_vec(), own)));
    }

    /// The mode of the new version of `file` once a piece of it is written.
    fn half_way(file: &Path) -> String {
        let new = hidden(file);
        crate::test_wait::Wait::new().until("a piece written", || std::fs::metadata(&new).is_ok_and(|m| m.len() > 0));
        format!("{:o}", mode(&new))
    }

    /// E.51: a private file pasted as a new one is private from before its first byte: under the hidden name, or under its
    /// own where no hidden file can be made. A new file that is a copy of none, a conversion, is as any other.
    #[test]
    fn a_new_copy_of_a_private_file_is_private_while_it_is_written() {
        for (hides, like) in [(true, true), (false, true), (true, false)] {
            let (dir, op, rt) = folder(&format!("new-{hides}-{like}"));
            std::fs::create_dir(dir.join("to")).unwrap();
            if !hides {
                fresh::takes_none(&op, "to/a.jpg");
            }
            let own = private(&dir.join("a.jpg"));
            let any = dir.join("any");
            std::fs::write(&any, b"").unwrap();
            let expected = if like { own } else { (mode(&any), String::new()) };
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            let rights = rights::Rights::of(&dir.join("a.jpg")).filter(|_| like);
            let paste = rt.spawn(rights::given(rights, async move { write_replacing(&op, "to/a.jpg", 6, rx, None, None, None).await.map(drop) }));
            for piece in [&b"ne"[..], b"we"] {
                rt.block_on(tx.send(Ok(bytes::Bytes::from_static(piece)))).unwrap();
            }
            let there = || std::fs::read_dir(dir.join("to")).unwrap().flatten().map(|e| e.path()).next().filter(|p| p.metadata().is_ok_and(|m| m.len() > 0));
            crate::test_wait::Wait::new().until("a piece written", || there().is_some());
            let new = there().unwrap();
            let meanwhile = (new.ends_with("a.jpg"), (mode(&new), attribute(&new)));
            rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"st")))).unwrap();
            drop(tx);
            rt.block_on(paste).unwrap().unwrap();
            let file = dir.join("to/a.jpg");
            let now = (std::fs::read(&file).unwrap(), (mode(&file), attribute(&file)));
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!((meanwhile, now), ((!hides, expected.clone()), (b"newest".to_vec(), expected)), "hidden: {hides}, a copy: {like}");
        }
    }

    /// E.47: a kept version, or a picture, copied over a file only its owner can read: the new one was open to others while
    /// it was written, and from then on.
    #[test]
    fn a_copy_over_a_private_file_is_private() {
        use std::io::Write;
        let (dir, _, _) = folder("copy");
        let (from, file) = (dir.join("from"), dir.join("copied.jpg"));
        let own = private(&file);
        // A pipe: the copy goes on as the test writes into it.
        // SAFETY: a C string ending in a zero.
        assert_eq!(unsafe { libc::mkfifo(c(from.to_str().unwrap()).as_ptr(), 0o600) }, 0);
        let copy = std::thread::spawn({
            let (from, file) = (from.clone(), file.clone());
            move || crate::kept::copy_whole(&from, &file)
        });
        let mut pipe = std::fs::File::options().write(true).open(&from).unwrap();
        pipe.write_all(b"new").unwrap();
        let meanwhile = half_way(&file);
        pipe.write_all(b"est").unwrap();
        drop(pipe);
        copy.join().unwrap().unwrap();
        let now = (std::fs::read(&file).unwrap(), (mode(&file), attribute(&file)));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((meanwhile.as_str(), now), ("600", (b"newest".to_vec(), own)));
    }

    /// E.47: a paste over a private file with two names, written next to it and then into it: open to nobody else meanwhile,
    /// and both names keep what they have. Where the disk takes no more, the new file takes the name, private too.
    #[test]
    fn a_paste_over_a_private_file_with_two_names_is_private() {
        if crate::audit_family_1::own_folder("replace::private_tests::linux::a_paste_over_a_private_file_with_two_names_is_private") {
            return;
        }
        for gone in [false, true] {
            let (dir, op, rt) = folder(&format!("names-{gone}"));
            let (file, second) = (dir.join("a.jpg"), dir.join("b.jpg"));
            let own = private(&file);
            std::fs::hard_link(&file, &second).unwrap();
            if gone {
                unplug(&op.local_file("a.jpg").unwrap());
            }
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            let saving = rt.spawn(async move { write_file(&op, "a.jpg", 6, rx, Some(true)).await });
            rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"new")))).unwrap();
            let meanwhile = half_way(&file);
            rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"est")))).unwrap();
            drop(tx);
            assert_eq!(rt.block_on(saving).unwrap().is_err(), gone);
            let now = (std::fs::read(&file).unwrap(), (mode(&file), attribute(&file)), (mode(&second), attribute(&second)));
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!((meanwhile.as_str(), now), ("600", (b"newest".to_vec(), own.clone(), own)), "the disk gone: {gone}");
        }
    }
}

/// The same on Windows: who may read the file (its ACL), its attributes and its other streams.
#[cfg(windows)]
#[test]
fn a_file_saved_keeps_its_permissions() {
    use std::os::windows::fs::MetadataExt;
    let (dir, op, rt) = folder("keeps");
    let user = std::env::var("USERNAME").unwrap();
    // Of the control word (bits 16 to 31 of the descriptor), only whether the folder's permissions are kept out.
    let dacl = |p: &Path| {
        let mut sd = super::like::security(p).unwrap();
        sd[0] &= !0xffff_0000 | 0x1000_0000;
        sd
    };
    for way in WAYS {
        for how in [Deletion::TrashFolder, Deletion::Permanent] {
            let name = format!("private-{way}-{how:?}.jpg");
            let file = dir.join(&name);
            std::fs::write(&file, BEFORE).unwrap();
            let zone = b"[ZoneTransfer]\r\nZoneId=3\r\n";
            let stream = dir.join(format!("{name}:Zone.Identifier"));
            std::fs::write(&stream, zone).unwrap();
            let any = dacl(&file);
            let acl = std::process::Command::new("icacls").arg(&file).args(["/inheritance:r", "/grant:r", &format!("{user}:(F)")]).output().unwrap();
            assert!(acl.status.success(), "icacls: {}", String::from_utf8_lossy(&acl.stdout));
            assert!(std::process::Command::new("attrib").arg("+h").arg(&file).status().unwrap().success());
            let own = dacl(&file);
            assert_ne!(own, any, "the folder's permissions would pass for the file's");
            let (tx, rx) = std::sync::mpsc::channel();
            let new = hidden(&file);
            meanwhile::once(&name, move || tx.send(new).unwrap());
            rt.block_on(saved(&op, way, &name, how));
            assert!(rx.recv().is_ok());
            assert_eq!((std::fs::read(&file).unwrap(), dacl(&file) == own), (MADE.to_vec(), true), "{name}");
            assert_eq!(std::fs::read(&stream).unwrap(), zone, "{name}");
            assert_ne!(std::fs::metadata(&file).unwrap().file_attributes() & 2, 0, "{name}: hidden");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `file` given to its user to read, and to nobody anything else, whatever permissions it was made with. `/inheritance:r`
/// takes away only those that came from the folder and `/grant:r` only the user's own: a file made in a folder that hands
/// none down has entries of its own, those of the token of who made it (for an administrator, the administrators and the
/// system), which both leave there: an administrator could still write it. `/reset` takes those away first.
#[cfg(windows)]
fn only_read(file: &Path) {
    let read = format!("{}:(R)", std::env::var("USERNAME").unwrap());
    for args in [&["/reset"][..], &["/inheritance:r", "/grant:r", &read]] {
        let acl = std::process::Command::new("icacls").arg(file).args(args).output().unwrap();
        assert!(acl.status.success(), "icacls {args:?}: {}", String::from_utf8_lossy(&acl.stdout));
    }
}

/// The permissions of `file` as `icacls` lists them, for what a test says when they are not those it set.
#[cfg(windows)]
fn permissions(file: &Path) -> String {
    let listed = std::process::Command::new("icacls").arg(file).output();
    listed.map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// A photo the user may read and not write, in a folder where they may do anything: refused before anything is written, as
/// on Linux (`read_only_stays`). R05.1: a new version made for it all the same, as the settings and the copy of a kept
/// version do, can be opened to be written, and then has its permissions.
#[cfg(windows)]
#[test]
fn a_file_the_user_may_only_read_is_left_as_it_is() {
    let (dir, op, rt) = folder("only-read");
    let file = dir.join("only-read.jpg");
    std::fs::write(&file, BEFORE).unwrap();
    only_read(&file);
    let open = |f: &Path| std::fs::OpenOptions::new().write(true).open(f).map(drop);
    let denied = |f: &Path| open(f).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
    assert!(denied(&file), "opened to be written, {:?}: this proves nothing. Its permissions:\n{}", open(&file), permissions(&file));
    for way in WAYS {
        for how in [Deletion::TrashFolder, Deletion::Permanent] {
            let e = rt.block_on(save(&op, way, "only-read.jpg", how)).expect_err(way);
            assert_eq!(crate::fault::recognise(&e.1), Some((crate::fault::Kind::Denied, Some("only-read.jpg".into()))), "{way}, {how:?}: {e:?}");
            assert_eq!(std::fs::read(&file).unwrap(), BEFORE, "{way}, {how:?}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "{way}, {how:?}: something left beside it");
        }
    }
    let new = hidden(&file);
    drop(local::new_hidden(&new, Some(&file)).unwrap());
    std::fs::write(&new, MADE).unwrap();
    local::like_old(&new, &file).unwrap();
    assert!(denied(&new), "open to be written now, {:?}. Its permissions:\n{}", open(&new), permissions(&new));
    assert_eq!(std::fs::read(&new).unwrap(), MADE);
    std::fs::remove_dir_all(&dir).unwrap();
}
