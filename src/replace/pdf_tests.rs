//! A PDF made anew written over the original (`replace_pdf`): whatever goes wrong, the original is
//! where it was, whole. The files are made up, a few words each.

use super::*;
use crate::replaced::Away;
use crate::source::{Deletion, TRASH_DIR};

const BEFORE: &[u8] = b"%PDF- made up: the original";
const MADE: &[u8] = b"%PDF- made up: the pages kept";

type Files = Vec<(String, Vec<u8>)>;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

fn always(yes: bool) -> Still {
    std::sync::Arc::new(move |_| yes.then_some(()).ok_or("save-file-changed"))
}

/// The files below `dir`, by their path in it.
fn files(dir: &std::path::Path) -> Files {
    let mut all = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            match e.path() {
                p if p.is_dir() => dirs.push(p),
                p => all.push((p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap())),
            }
        }
    }
    all.sort();
    all
}

/// A folder of this computer with `a.pdf`, `before` done to it, and what `save` leaves in it.
fn on_disk<T>(name: &str, before: impl FnOnce(&std::path::Path), save: impl AsyncFnOnce(&Store) -> T) -> (T, Files) {
    let dir = std::env::temp_dir().join(format!("eyecansee-replace-pdf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), BEFORE).unwrap();
    before(&dir);
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let r = rt().block_on(save(&op));
    let left = files(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    (r, left)
}

fn only_the_original() -> Files {
    vec![("a.pdf".to_string(), BEFORE.to_vec())]
}

/// The new file in its place, the original in the trash of its folder, and where it is said, also
/// with another one of that name there already.
#[test]
fn a_pdf_takes_the_place_of_the_original() {
    let other = |dir: &std::path::Path| {
        std::fs::create_dir_all(dir.join(TRASH_DIR)).unwrap();
        std::fs::write(dir.join(TRASH_DIR).join("a.pdf"), b"another").unwrap();
    };
    let (r, left) = on_disk("place", other, async |op: &Store| replace_pdf(op, "a.pdf", MADE.into(), Deletion::TrashFolder, always(true)).await);
    let Ok(Some(Away::Folder { place, held, .. })) = r else { panic!("{r:?}") };
    let own = |p: &std::path::Path| p.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!((own(&place), own(&held)), ("a.pdf".to_string(), "a (2).pdf".to_string()));
    let trash = |name: &str| format!("{TRASH_DIR}/{name}");
    assert_eq!(left, [(trash("a (2).pdf"), BEFORE.to_vec()), (trash("a.pdf"), b"another".to_vec()), ("a.pdf".to_string(), MADE.to_vec())]);
    // For good: nowhere to come back from.
    let (r, left) = on_disk("good", |_| {}, async |op: &Store| replace_pdf(op, "a.pdf", MADE.into(), Deletion::Permanent, always(true)).await);
    assert_eq!((r, left), (Ok(None), vec![("a.pdf".to_string(), MADE.to_vec())]));
}

/// Read again and not as it was made (a disk that writes less, or something else), or not written
/// at all (a full disk): only the original is left, untouched.
#[test]
fn a_pdf_not_written_whole_leaves_the_original() {
    for written in [&MADE[..9], b"", b"%PDF- made up: the pages kepT"] {
        let (r, left) = on_disk("short", |_| {}, async |op: &Store| {
            let write = |new: String| async move { op.write_chunks(&new, written.len() as u64, whole(written)).await };
            swap(op, "a.pdf", write, Some(Reread::bytes(MADE.into(), Some(always(true)))), Deletion::TrashFolder, true, None).await.map_err(|e| e.0)
        });
        assert_eq!((r, left), (Err("tiff-error-check"), only_the_original()), "{written:?}");
    }
    let (r, left) = on_disk("full", |_| {}, async |op: &Store| {
        // The disk fills up after the first piece.
        let write = |new: String| async move {
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            tx.send(Ok(bytes::Bytes::from_static(&MADE[..5]))).await.unwrap();
            tx.send(Err(std::io::Error::from(std::io::ErrorKind::StorageFull))).await.unwrap();
            drop(tx);
            op.write_chunks(&new, MADE.len() as u64, rx).await
        };
        swap(op, "a.pdf", write, Some(Reread::bytes(MADE.into(), Some(always(true)))), Deletion::TrashFolder, true, None).await.is_err()
    });
    assert_eq!((r, left), (true, only_the_original()));
}

/// The original is no longer the file the new one was made from, asked after the new file is
/// written: nothing takes its place, nothing goes to the trash, nothing of ours is left.
#[test]
fn a_pdf_changed_meanwhile_is_not_replaced() {
    let (r, left) = on_disk("changed", |_| {}, async |op: &Store| replace_pdf(op, "a.pdf", MADE.into(), Deletion::TrashFolder, always(false)).await);
    assert_eq!((r, left), (Err(("save-file-changed", "a.pdf".to_string())), only_the_original()));
}

/// The trash of the folder cannot be made: everything back as it was.
#[test]
fn a_pdf_whose_original_cannot_go_to_the_trash_stays() {
    let blocked = |dir: &std::path::Path| std::fs::write(dir.join(TRASH_DIR), b"a file in its place").unwrap();
    let (r, left) = on_disk("refused", blocked, async |op: &Store| replace_pdf(op, "a.pdf", MADE.into(), Deletion::TrashFolder, always(true)).await.map_err(|e| e.0));
    assert_eq!(r, Err("error-trash-failed"));
    assert_eq!(left, [(TRASH_DIR.to_string(), b"a file in its place".to_vec()), ("a.pdf".to_string(), BEFORE.to_vec())]);
}

/// On mtp-rs's virtual phone the original is read again right before it is touched: one changed
/// there meanwhile stays, one still the same is replaced.
#[test]
fn a_pdf_of_a_phone_is_read_before_it_is_replaced() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-replace-pdf-phone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Docs")).unwrap();
    std::fs::write(root.join("Docs/a.pdf"), BEFORE).unwrap();
    let serial = format!("eyecansee-test-pdf-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = rt();
    let path = "Internal storage/Docs/a.pdf";
    let made_from = |bytes: &'static [u8]| -> Still { std::sync::Arc::new(move |now| (now == Some(bytes)).then_some(()).ok_or("save-file-changed")) };
    let changed = rt.block_on(replace_pdf(&phone, path, MADE.into(), Deletion::Permanent, made_from(b"%PDF- as it was once")));
    let there = files(&root.join("Docs"));
    let saved = rt.block_on(replace_pdf(&phone, path, MADE.into(), Deletion::Permanent, made_from(BEFORE)));
    let after = files(&root.join("Docs"));
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!((changed, there), (Err(("save-file-changed", "a.pdf".to_string())), only_the_original()));
    assert_eq!((saved, after), (Ok(None), vec![("a.pdf".to_string(), MADE.to_vec())]));
}
