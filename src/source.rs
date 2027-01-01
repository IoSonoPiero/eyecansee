//! Where the images come from: local disk and FTP through OpenDAL, SFTP servers (`sftp.rs`) and
//! phones connected directly over MTP (`mtp://<serial>/`).
//! Every source has its root at the top, so the folder tree can climb all the way up.
//! Folders are paths relative to the root ending in `/` ("" is the root).
//! Here the operations of every source (`Store`); local disks in `local`, addresses and paths in
//! `paths`, a folder's listing in `listing`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use opendal::Operator;

pub(crate) mod arrived;
mod dal;
pub(crate) mod fat_names;
pub(crate) mod grown;
mod listing;
mod local;
mod paths;
mod share_server;
pub(crate) mod stamp;
mod store;
#[cfg(test)]
pub(crate) use store::tests as store_tests;
pub(crate) use dal::{delete as dal_delete, is_folder as dal_is_folder};
pub use listing::{File, Listing, natural};
#[cfg(target_os = "linux")]
pub(crate) use local::{flag_refused, rename_flagged, rename_unflagged};
pub(crate) use local::{folder_on_disk, gone, listed_date, local_path, rename_back_free, rename_free, rename_patient, set_modified};
#[cfg(windows)]
pub(crate) use local::{patiently, rename_back};
pub(crate) use store::{given_back, off};
#[cfg(all(test, target_os = "linux"))]
pub(crate) use local::NO_LINKS;
use local::{bad_name, fs_gvfs, gvfs_permit, list, local_items};
pub(crate) use paths::{bare_host, decode, same_form, server_base, server_folder, server_path, split};
pub use paths::{in_gvfs, name, new_name_fits, open, parent, safe_name, shown_path, typed_name_fits, windows_folder, windows_name, windows_temp_copy};

/// Translatable error: Fluent message id and technical detail.
pub type Error = (&'static str, String);

/// Id of the "not found" error, recognised by cache maintenance.
pub const NOT_FOUND: &str = "error-not-found";
/// A folder or file of this computer, typed in the address bar or given otherwise, that does not
/// exist; with the address. Not a file gone meanwhile (`NOT_FOUND`, said as `fault::Kind::NotFound`).
pub const ADDRESS_MISSING: &str = "error-address-missing";
/// A network address on Windows (`\\server\share\…`) that is not there: the network, the server
/// or its share out of reach, said so with the address instead of `ADDRESS_MISSING` (P87, 9/12).
pub const NETWORK_UNREACHED: &str = "error-network-unreached";
/// A local name that is not valid UTF-8 (`bad_name`).
pub const BAD_NAME: &str = "error-bad-name";

/// Id of the error of a server that does not answer in time (connection, login, start), with
/// the server as detail (#75).
pub const SILENT: &str = "error-server-silent";

/// Folders below the one walked or searched, at most: deeper than real trees, and an end to a
/// server that lists folders without end, such as links it does not show as links (#183).
pub const MAX_DEPTH: usize = 64;

/// An error when `dir` lies more than `MAX_DEPTH` folders below `top`: a copy stops rather than
/// leave out what is deeper, which a move would then delete with the original.
pub fn too_deep(top: &str, dir: &str) -> Result<(), Error> {
    if dir[top.len()..].matches('/').count() > MAX_DEPTH { Err(("error-too-deep", dir.to_string())) } else { Ok(()) }
}

/// Chunks of a file being copied, from the reader to the writer (`Store::send_chunks`).
pub type Chunks = tokio::sync::mpsc::Sender<std::io::Result<Bytes>>;

/// Size of the chunks read from disks and servers.
const CHUNK: u64 = 1 << 20;

pub use crate::trash::{android_trashed, aside_name, free_name, free_name_by, in_trash, is_taken, is_trash, leftover, listed_in, of_trash, restore_place, same_name, save_names, saved_image, shown, taken_as, trash_of, Conflict, Deletion, TRASH_DIR};

#[cfg(test)]
thread_local! {
    /// Folders read by `Store::names` on this thread: a paste must not read one per file (#90).
    pub static FOLDERS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Folders listed whole (`Store::list_once`) on this thread: each is a round trip, long on a
    /// phone or a server.
    pub static LISTINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Questions "is this a folder?" (`Store::is_dir`) on this thread: on a phone, asked of a
    /// file, each is a listing of its folder (`Phone::locate`).
    pub static DIRS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Run once just before an empty folder is removed (`drop_empty_trash`, `remove_empty_dir`
    /// on a phone): something arriving in it after the check (audit 6/12, F.2).
    pub static REMOVING: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Bytes `Store::read` and `Store::read_range` gave on this thread: a picture too large for the
    /// memory is told from its start, not read whole (#177).
    pub static BYTES_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Reads (`Store::read`, `Store::read_range`) on this thread: each is a round trip on a phone or
    /// a server.
    pub static READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The largest piece of a file held at once on this thread: a read (`Store::read`,
    /// `Store::read_range`) or a chunk of `Store::send_chunks`.
    pub static LARGEST_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Moves into a trash of a phone that found its lock taken (`Phone::trash_turn`), and wait for it.
#[cfg(test)]
pub(crate) static TRASH_WAITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// What a test set in `REMOVING`, run now.
#[cfg(test)]
pub fn removing() {
    if let Some(arrive) = REMOVING.with(|h| h.borrow_mut().take()) {
        arrive();
    }
}

#[cfg(test)]
tokio::task_local! {
    /// The copies of this task wait after the second chunk of a file of this computer or of a
    /// phone, with others to come, until the test closes it: what it does meanwhile comes half way,
    /// on any disk. Not after the first: OpenDAL's writer keeps it until another comes.
    pub(crate) static HALF_WAY: Arc<tokio::sync::Semaphore>;
}

/// Between two chunks of a file read, for `HALF_WAY`.
#[cfg(test)]
pub(crate) async fn half_way() {
    if let Ok(go) = HALF_WAY.try_with(Arc::clone) {
        let _ = go.acquire().await;
    }
}

/// `work`, about to go to a task of its own, held half way as what starts it is (`HALF_WAY`).
#[cfg(test)]
pub(crate) fn held_half_way(work: impl Future<Output = ()>) -> impl Future<Output = ()> {
    let (go, work) = (HALF_WAY.try_with(Arc::clone).ok(), Box::pin(work));
    async move {
        match go {
            Some(go) => HALF_WAY.scope(go, work).await,
            None => work.await,
        }
    }
}

/// A piece held in memory, for `LARGEST_READ`.
#[cfg(test)]
fn held(len: usize) {
    LARGEST_READ.with(|n| n.set(n.get().max(len as u64)));
}

/// The bytes of a read, added to `BYTES_READ`.
#[cfg(test)]
fn counted(r: &Result<Vec<u8>, Error>) {
    READS.with(|n| n.set(n.get() + 1));
    if let Ok(bytes) = r {
        BYTES_READ.with(|n| n.set(n.get() + bytes.len() as u64));
        held(bytes.len());
    }
}

/// The operations the app needs, the same for all sources.
#[derive(Clone)]
pub enum Store {
    Dal(Operator),
    Mtp(Arc<crate::mtp::Phone>),
    Sftp(Arc<crate::sftp::Server>),
    Ftp(Arc<crate::ftp::Server>),
}

/// Files a read found gone: not there any more, or a stale MTP handle (the phone re-keyed the
/// object after a change made on the phone itself), or removed by a phone's event while the
/// viewer showed them (`mark_gone`). The app reads the folder again (`App::notice_gone`).
static GONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The tests that take what `GONE` holds, one at a time: one would take what another waits for.
#[cfg(test)]
pub(crate) static GONE_TESTS: Mutex<()> = Mutex::new(());

pub fn mark_gone(path: String) {
    GONE.lock().unwrap().push(path);
}

pub fn is_gone((id, detail): &Error) -> bool {
    *id == NOT_FOUND || detail.contains("stale object handle")
}


/// The paths found gone since the last call.
pub fn take_gone() -> Vec<String> {
    std::mem::take(&mut *GONE.lock().unwrap())
}

pub(crate) fn dal_error(e: opendal::Error) -> Error {
    let id = match e.kind() {
        opendal::ErrorKind::NotFound => NOT_FOUND,
        // FTP "530 Not logged in" comes as an unexpected error.
        _ if e.to_string().contains("[530]") => "error-login",
        _ => "error-detail",
    };
    (id, e.to_string())
}

/// A folder link that is no longer one when a move removes it (`Store::remove_link`): left where
/// it is, said with its name (`fault::NOT_A_LINK`).
fn not_a_link(link: &str) -> Error {
    (crate::fault::NOT_A_LINK, format!("{}\u{1}", name(link)))
}


/// The chunks of a file of `size` bytes passed on as they come, counted: more bytes than `size`,
/// or fewer when they end, is an error at the end of them, so the writer deletes what it wrote
/// (audit 2.23). The second value moves them and must run beside the writer. A size of
/// `NO_TRUE_SIZE` is not checked.
pub(crate) fn sized(name: &str, size: u64, mut chunks: ChunksIn) -> (ChunksIn, impl std::future::Future<Output = ()>) {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let name = name.to_string();
    let known = size != NO_TRUE_SIZE;
    let relay = async move {
        let mut got = 0u64;
        while let Some(chunk) = chunks.recv().await {
            let chunk = chunk.and_then(|c| {
                got += c.len() as u64;
                if known && got > size { Err(std::io::Error::other(format!("{name}: longer than expected ({size} bytes)"))) } else { Ok(c) }
            });
            let stop = chunk.is_err();
            // A writer that stopped has its own error.
            if tx.send(chunk).await.is_err() || stop {
                return;
            }
        }
        if known && got != size {
            let _ = tx.send(Err(std::io::Error::other(format!("{name}: {got} bytes arrived of {size}")))).await;
        }
    };
    (rx, relay)
}

/// The size a phone gives for a file of 4 GB or more when it does not tell the true one: MTP
/// has 32 bits for it, mtp-rs asks the true size apart, and a phone that does not answer leaves
/// the largest (audit 27/11 F.11). It says nothing of the file. A file of exactly this size
/// is not checked either.
pub(crate) const NO_TRUE_SIZE: u64 = u32::MAX as u64;

/// What a writer receives: the chunks of `Store::send_chunks`.
pub(crate) type ChunksIn = tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>;

/// `Store::write_chunks` on this computer. The writer is closed before the file is deleted
/// (Windows does not delete an open file). The error of a full disk often comes only when the file
/// is closed: tokio writes in the background, the closing flushes (#90). Under gvfs not even then:
/// what was written is asked for (`arrived::whole`).
/// Only what this write made is deleted: where the name could not be opened, what is there (a
/// folder) is someone else's. OpenDAL opens it at the first bytes or at the closing, not before:
/// a save stopped is told of the file only then (`save_stop::opened`), as under gvfs nothing holds
/// the name meanwhile (ALTFIL).
async fn write_dal(op: &Operator, path: &str, mut chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>) -> Result<(), Error> {
    let _permit = gvfs_permit(op, path).await;
    let (mut made, held) = (false, !fs_gvfs(op, path));
    let r = async {
        #[cfg(test)]
        arrived::late(&local_path(op, path).join("opening"));
        let mut writer = dal::writer(op, path).await?;
        let mut wrote = 0;
        let mut steps = crate::stick::Steps::new(local_path(op, path));
        while let Some(chunk) = chunks.recv().await {
            let written = match chunk {
                _ if crate::paste_stop::asked() => Err(crate::paste_stop::CANCELLED),
                Ok(c) => {
                    let n = c.len();
                    wrote += n as u64;
                    let sent = writer.write(c).await;
                    if sent.is_ok() && n > 0 && !std::mem::replace(&mut made, true) {
                        crate::save_stop::opened(path);
                    }
                    match sent {
                        // Worded as OpenDAL's own errors (`fault::recognise`).
                        Ok(()) => steps.wrote_by_path(n).await.map_err(|e| ("error-detail", format!("write, context: {{ path: {path} }} => {e}"))),
                        Err(e) => Err(dal_error(e)),
                    }
                }
                Err(e) => Err(("error-detail", e.to_string())),
            };
            if let Err(e) = written {
                made = made || held && is_open(&mut writer).await;
                return Err(e);
            }
        }
        // In the tests: Cancel once the last piece is written.
        #[cfg(test)]
        crate::paste_stop::asked();
        if op.info().scheme() == "fs"
            && let Err(e) = fat_names::table_before_close(local_path(op, path), wrote).await
        {
            made = made || held && is_open(&mut writer).await;
            return Err(("error-detail", format!("write, context: {{ path: {path} }} => {e}")));
        }
        if let Err(e) = writer.close().await {
            made = made || held && is_open(&mut writer).await;
            return Err(dal_error(e));
        }
        made = true;
        arrived::whole(op, path, wrote).await
    }
    .await;
    // Before what was written is deleted, which could make the folder again.
    let r = match r {
        Err((id, e)) => Err((id, crate::stick::told_aside(&local_path(op, path), e).await)),
        r => r,
    };
    if let Err(e) = &r {
        // Never a folder that took the name meanwhile: `delete` removes an empty one.
        if made && !matches!(dal::is_folder(op, path).await, Ok(true)) {
            let gone = dal::delete(op, path).await;
            log!("write {path:?} failed ({e:?}), what was written deleted: {gone:?}");
        } else {
            log!("write {path:?} failed ({e:?}), nothing of it was made");
        }
    }
    r
}

/// Whether a write that failed has its file open, the write given up. On a disk OpenDAL gives up
/// nothing, "unsupported", once the file is open; one that is not, it tries to open again, so that
/// the empty file that held the name (`transfer::claim`) counts as made here, and goes. Not to be
/// asked where nothing holds the name (gvfs): it would empty the file of someone else.
async fn is_open(writer: &mut opendal::Writer) -> bool {
    matches!(writer.abort().await, Err(e) if e.kind() == opendal::ErrorKind::Unsupported)
}

#[derive(Clone)]
pub struct Source {
    pub op: Store,
    /// Prefix shown in the address bar: "/", "C:\", "ftp://user@host/".
    pub base: String,
    /// Initial folder.
    pub dir: String,
    /// Image to open straight away, if the address pointed to a file.
    pub start: Option<String>,
    /// A server address without a folder: it opens in the folder the server starts in
    /// (`Loader::home`), which is known only once connected.
    pub home: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use opendal::services;

    /// A walk stops past `MAX_DEPTH` folders below where it started, not at it (#183).
    #[test]
    fn walk_depth_limit() {
        let deep = |n: usize| format!("top/{}", "d/".repeat(n));
        assert!(too_deep("top/", "top/").is_ok());
        assert!(too_deep("top/", &deep(MAX_DEPTH)).is_ok());
        assert_eq!(too_deep("top/", &deep(MAX_DEPTH + 1)), Err(("error-too-deep", deep(MAX_DEPTH + 1))));
    }

    /// Audit 2.24: a hidden file of a save in a folder makes a listing read it once more to tidy
    /// up (`recover`), and again only when that changed something. The new file of a save on
    /// its way (`save_lock::saving`) is not even looked at; an original that stays hidden (its image is
    /// there, and here nobody has said where it goes: `save_left`) costs the read of the names, not a second listing.
    #[test]
    fn audit_2_24_hidden_file_of_a_save_read_once() {
        let root = std::env::temp_dir().join(format!("eyecansee-2-24-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["saving-2-24", "aside-2-24", "cut-2-24"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("saving-2-24/a.jpg"), b"a").unwrap();
        std::fs::write(root.join("saving-2-24/.a.jpg.eyecansee-new"), b"writing").unwrap();
        std::fs::write(root.join("aside-2-24/b.jpg"), b"b").unwrap();
        std::fs::write(root.join("aside-2-24/.b.jpg.eyecansee-old"), b"b old").unwrap();
        std::fs::write(root.join("cut-2-24/.c.jpg.eyecansee-old"), b"c").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let reads = |dir: &str| {
            LISTINGS.with(|n| n.set(0));
            FOLDERS_READ.with(|n| n.set(0));
            let l = rt.block_on(op.list(dir)).unwrap();
            (l.files.len(), LISTINGS.with(|n| n.get()) + FOLDERS_READ.with(|n| n.get()))
        };
        let save = crate::save_lock::saving(&op, vec!["saving-2-24/a.jpg".into()]);
        let saving = reads("saving-2-24/");
        drop(save);
        let aside = reads("aside-2-24/");
        let cut = reads("cut-2-24/");
        // (files, folder reads): a save on its way, one listing; an original left hidden, a
        // listing and its names; an original whose image is missing takes its name back, and
        // only then is the folder read again.
        assert_eq!([saving, aside, cut], [(1, 1), (1, 2), (1, 3)]);
        assert!(root.join("cut-2-24/c.jpg").exists() && root.join("saving-2-24/.a.jpg.eyecansee-new").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Audit 2.30 (Q30): a file of this computer that became shorter while it was read, and a
    /// folder link that is no longer one when a move removes it, are said in the user's language
    /// with the name; they reached the user as "album/a.jpg: file shorter than expected" and "not
    /// a link". The folder stays where it is.
    #[test]
    fn q30_local_errors_said_with_a_name() {
        let dir = std::env::temp_dir().join(format!("eyecansee-q30-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album/folder")).unwrap();
        // As long as a chunk: the next read, past its end, brings nothing.
        std::fs::write(dir.join("album/a.jpg"), vec![7; CHUNK as usize]).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let r = rt.block_on(op.send_chunks("album/a.jpg", CHUNK + 100, tx, &AtomicU64::new(0), &AtomicBool::new(false)));
        assert_eq!(r, Err(("error-file-shrank", "a.jpg\u{1}".to_string())));
        assert_eq!(rt.block_on(op.remove_link("album/folder/")), Err(("error-not-a-link", "folder\u{1}".to_string())));
        assert!(dir.join("album/folder").is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A read of a file that is not there any more is noticed, so the folder gets read again.
    #[test]
    fn gone_noticed() {
        let _one = GONE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        assert!(is_gone(&(NOT_FOUND, "a.jpg".into())));
        assert!(is_gone(&("error-detail", "stale object handle (device re-keyed it; re-list and retry)".into())));
        assert!(!is_gone(&("error-detail", "timeout".into())));
        let dir = std::env::temp_dir().join(format!("eyecansee-gone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _ = take_gone();
        assert!(rt.block_on(op.read("a.jpg")).is_ok());
        // A name no other test reads: a read of a "b.jpg" missing in another test's folder would
        // put one more in the list and make four.
        let gone = "gone-noticed.jpg";
        assert_eq!(rt.block_on(op.read(gone)).unwrap_err().0, NOT_FOUND);
        assert!(rt.block_on(op.read_range(gone, 0, 1)).is_err());
        assert!(rt.block_on(op.size(gone)).is_err());
        // Only this test's names: other tests running at the same time (the editor's saves) put
        // theirs in the same list, and on Windows one came between (2026-11-14, Windows 11).
        let mine = || take_gone().into_iter().filter(|p| p == gone).count();
        assert_eq!(mine(), 3);
        assert_eq!(mine(), 0, "taken once");
        // Not one being saved over: away for a moment (SALVGR).
        let save = crate::save_lock::saving(&op, vec![gone.to_string()]);
        assert!(rt.block_on(op.read(gone)).is_err() && rt.block_on(op.read_range(gone, 0, 1)).is_err() && rt.block_on(op.size(gone)).is_err());
        assert_eq!(mine(), 0, "taken for a file deleted");
        drop(save);
        assert!(rt.block_on(op.read(gone)).is_err());
        assert_eq!(mine(), 1, "really gone");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name that is not valid UTF-8 is listed with U+FFFD; reading it says the name cannot be
    /// read, not that the file is gone (issue #88). A folder with such a name says the same.
    #[cfg(unix)]
    #[test]
    fn name_not_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let _one = GONE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("eyecansee-not-utf8-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(std::ffi::OsStr::from_bytes(b"dir\xff"))).unwrap();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        std::fs::write(dir.join(std::ffi::OsStr::from_bytes(b"bad\xff\xfe.jpg")), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let listing = rt.block_on(op.list("")).unwrap();
        let files: Vec<_> = listing.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["a.jpg", "bad\u{FFFD}\u{FFFD}.jpg"], "still listed, marked");
        assert_eq!(listing.dirs, ["dir\u{FFFD}/"]);
        let _ = take_gone();
        let bad = (BAD_NAME, "bad\u{FFFD}\u{FFFD}.jpg".to_string());
        assert_eq!(rt.block_on(op.read(files[1])).unwrap_err(), bad);
        assert_eq!(rt.block_on(op.read_range(files[1], 0, 1)).unwrap_err(), bad);
        assert_eq!(rt.block_on(op.size(files[1])).unwrap_err(), bad);
        assert!(!take_gone().iter().any(|p| p.contains(char::REPLACEMENT_CHARACTER)), "not taken for a file gone");
        assert_eq!(rt.block_on(op.list("dir\u{FFFD}/")).err(), Some((BAD_NAME, "dir\u{FFFD}".to_string())));
        let arg = dir.join(std::ffi::OsStr::from_bytes(b"bad\xff\xfe.jpg"));
        assert_eq!(open(&arg.to_string_lossy()).err().map(|e| e.0), Some(BAD_NAME), "the same name given to the app");
        assert!(rt.block_on(op.read("nothing.jpg")).is_err());
        assert!(take_gone().contains(&"nothing.jpg".to_string()), "a file really gone is still noticed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Trash folder, permanent deletion and renaming, on a temporary folder.
    #[test]
    fn delete_and_rename() {
        let dir = std::env::temp_dir().join(format!("eyecansee-delete-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("photos")).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let trash = dir.join("photos").join(TRASH_DIR);
        for _ in 0..2 {
            std::fs::write(dir.join("photos/a.jpg"), b"x").unwrap();
            rt.block_on(op.delete("photos/a.jpg", Deletion::TrashFolder)).unwrap();
        }
        // The second one with the same name gets a prefix instead of replacing the first.
        assert!(!dir.join("photos/a.jpg").exists());
        assert!(trash.join("a.jpg").exists());
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 2);
        std::fs::write(dir.join("photos/b.jpg"), b"x").unwrap();
        rt.block_on(op.delete("photos/b.jpg", Deletion::Permanent)).unwrap();
        assert!(!dir.join("photos/b.jpg").exists());
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 2);
        // Folders: renamed, never over an existing name, and deleted with what is inside.
        std::fs::create_dir_all(dir.join("photos/sub")).unwrap();
        std::fs::write(dir.join("photos/sub/c.jpg"), b"x").unwrap();
        assert_eq!(rt.block_on(op.rename("photos/sub/", "renamed")).unwrap(), "photos/renamed/");
        assert!(dir.join("photos/renamed/c.jpg").exists());
        std::fs::write(dir.join("photos/d.jpg"), b"x").unwrap();
        assert_eq!(rt.block_on(op.rename("photos/d.jpg", "renamed")).unwrap_err().0, "error-exists");
        rt.block_on(op.delete("photos/renamed/", Deletion::Permanent)).unwrap();
        assert!(!dir.join("photos/renamed").exists());

        // Back from the trash: a taken name is asked about, then kept both or replaced.
        assert!(trash.join("a (2).jpg").exists());
        std::fs::write(dir.join("photos/a.jpg"), b"new").unwrap();
        let t = format!("photos/{TRASH_DIR}/");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a.jpg"), Conflict::Ask)).unwrap_err().0, "error-exists");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a.jpg"), Conflict::KeepBoth)).unwrap(), "photos/a (3).jpg");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a (2).jpg"), Conflict::Ask)).unwrap(), "photos/a (2).jpg");
        // Folders merge: what is only in the trash moves, the same name is kept twice.
        std::fs::create_dir_all(dir.join("photos/f/inner")).unwrap();
        std::fs::write(dir.join("photos/f/x.jpg"), b"1").unwrap();
        rt.block_on(op.delete("photos/f/", Deletion::TrashFolder)).unwrap();
        std::fs::create_dir_all(dir.join("photos/f")).unwrap();
        std::fs::write(dir.join("photos/f/x.jpg"), b"2").unwrap();
        assert_eq!(rt.block_on(op.restore(&format!("{t}f/"), Conflict::Merge)).unwrap(), "photos/f/");
        assert!(dir.join("photos/f/inner").is_dir() && dir.join("photos/f/x (2).jpg").exists());
        assert!(!trash.join("f").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Renaming to a name that differs only in case, on a disk that tells case apart: another
    /// file with that name is never replaced (audit 1.19).
    #[test]
    fn rename_case_not_over_another_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-rename-case-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"small").unwrap();
        std::fs::write(dir.join("A.jpg"), b"CAPITAL").unwrap();
        let both = std::fs::read_dir(&dir).unwrap().count() == 2;
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(op.rename("a.jpg", "A.jpg"));
        let kept = (std::fs::read(dir.join("a.jpg")), std::fs::read(dir.join("A.jpg")));
        std::fs::remove_dir_all(&dir).unwrap();
        // A disk that does not tell case apart (Windows) made one file of the two: nothing to see.
        if both {
            assert_eq!(r.unwrap_err().0, "error-exists");
            assert_eq!((kept.0.unwrap(), kept.1.unwrap()), (b"small".to_vec(), b"CAPITAL".to_vec()));
        }
    }

    /// In `dir`, on a disk that does not tell case apart: a file and a folder renamed changing
    /// only the case (`IMG_1.JPG` to `img_1.jpg`), refused as "already exists" (audit 1.19).
    fn rename_only_case_in(dir: &std::path::Path) {
        let dir = dir.join(format!("eyecansee-only-case-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        std::fs::write(dir.join("IMG_1.JPG"), b"x").unwrap();
        std::fs::write(dir.join("Sub/in.jpg"), b"y").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let file = rt.block_on(op.rename("IMG_1.JPG", "img_1.jpg"));
        let folder = rt.block_on(op.rename("Sub/", "sub"));
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let contents = (std::fs::read(dir.join("img_1.jpg")).ok(), std::fs::read(dir.join("sub/in.jpg")).ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((file, folder), (Ok("img_1.jpg".to_string()), Ok("sub/".to_string())));
        assert_eq!(names, ["img_1.jpg", "sub"], "the new names on the disk");
        assert_eq!(contents, (Some(b"x".to_vec()), Some(b"y".to_vec())));
    }

    /// Windows' own disks do not tell case apart.
    #[cfg(windows)]
    #[test]
    fn rename_only_case_windows() {
        rename_only_case_in(&std::env::temp_dir());
    }

    /// On Linux, in a folder of a disk that does not tell case apart (FAT, exFAT), given by
    /// `EYECANSEE_CASELESS_DIR`: for example an image made with `mkfs.vfat` and mounted.
    #[test]
    #[ignore = "needs a folder on FAT or exFAT: EYECANSEE_CASELESS_DIR"]
    fn rename_only_case_caseless_live() {
        let dir = std::env::var_os("EYECANSEE_CASELESS_DIR").expect("EYECANSEE_CASELESS_DIR: a folder on a FAT or exFAT disk");
        rename_only_case_in(std::path::Path::new(&dir));
    }

    /// Chunks that bring `got` bytes, then end.
    fn chunks_of(got: &[u8]) -> tokio::sync::mpsc::Receiver<std::io::Result<Bytes>> {
        let (tx, rx) = tokio::sync::mpsc::channel(2);
        tx.try_send(Ok(Bytes::copy_from_slice(got))).unwrap();
        rx
    }

    /// Audit 2.23 (a): a file written from chunks that bring fewer or more bytes than its size is
    /// an error, and nothing of it is left: a move would delete the original after a copy taken
    /// for whole. On this computer, a new file and one saved over (`replace::write_file`).
    #[test]
    fn audit_2_23_bytes_written_checked_against_the_size() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sized-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        std::fs::write(dir.join("old.jpg"), b"the original").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let short = rt.block_on(op.write_chunks("short.jpg", 10, chunks_of(b"12345")));
        let long = rt.block_on(op.write_chunks("long.jpg", 3, chunks_of(b"12345")));
        let exact = rt.block_on(op.write_chunks("exact.jpg", 5, chunks_of(b"12345")));
        let over = rt.block_on(crate::replace::write_file(&op, "old.jpg", 10, chunks_of(b"new"), Some(true)));
        let left = |n: &str| std::fs::read(dir.join(n)).ok();
        let (short_left, long_left, exact_left, old) = (left("short.jpg"), left("long.jpg"), left("exact.jpg"), left("old.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(short.is_err() && short_left.is_none(), "fewer bytes: {short:?}, left {short_left:?}");
        assert!(long.is_err() && long_left.is_none(), "more bytes: {long:?}, left {long_left:?}");
        assert_eq!((exact, exact_left.as_deref()), (Ok(()), Some(&b"12345"[..])));
        assert!(over.is_err(), "saved over with fewer bytes: {over:?}");
        assert_eq!(old.as_deref(), Some(&b"the original"[..]));
    }

    /// After an error only what the write made is deleted: an empty folder under that name stays
    /// (a deletion by name takes it), whether the write fails at the bytes, at the closing of an
    /// empty file or before any byte came. The empty file that held the name
    /// (`transfer::claim`) goes, also when nothing was ever written in it.
    #[test]
    fn a_failed_write_deletes_only_what_it_made() {
        let dir = std::env::temp_dir().join(format!("eyecansee-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder.jpg")).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let broken = || {
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            tx.try_send(Err(std::io::Error::other("the reader stopped"))).unwrap();
            rx
        };
        let folder = [("bytes", 5, chunks_of(b"12345")), ("closing", 0, chunks_of(b"")), ("no bytes", 5, broken())].map(|(what, size, chunks)| {
            let r = rt.block_on(op.write_chunks("folder.jpg", size, chunks));
            (what, r.is_err(), dir.join("folder.jpg").is_dir())
        });
        rt.block_on(crate::transfer::claim(&op, "held.jpg")).unwrap();
        let held = rt.block_on(op.write_chunks("held.jpg", 5, broken()));
        let left = dir.join("held.jpg").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(folder, [("bytes", true, true), ("closing", true, true), ("no bytes", true, true)], "(failed, the folder still there)");
        assert!(held.is_err() && !left, "{held:?}, the file that held the name left: {left}");
    }

    /// Piero, 27/12: a stick pulled out while a new file is written on it (a save, a picture converted, a
    /// paste), its folder gone with it: said so, and no longer with the code Linux gives. The folder is
    /// removed once the file is open; the error is the one the kernel gives then.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_write_on_a_stick_pulled_out_says_so() {
        let dir = std::env::temp_dir().join(format!("eyecansee-pulled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let write = |pulled: bool| {
            std::fs::create_dir_all(dir.join("stick")).unwrap();
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            let stick = dir.join("stick");
            let feed = async move {
                tx.send(Ok(Bytes::from_static(b"12345"))).await.unwrap();
                while !stick.join("new.jpg").exists() {
                    tokio::task::yield_now().await;
                }
                if pulled {
                    std::fs::remove_dir_all(&stick).unwrap();
                }
                tx.send(Err(std::io::Error::from_raw_os_error(libc::EIO))).await.unwrap();
            };
            let write = async { tokio::join!(op.write_chunks("stick/new.jpg", 10, rx), feed).0 };
            let r = tokio::runtime::Runtime::new().unwrap().block_on(async { tokio::time::timeout(std::time::Duration::from_secs(60), write).await });
            r.expect("the file never made").unwrap_err()
        };
        let (pulled, failing) = (write(true), write(false));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(pulled.1.contains("(os error 5)"), "the raw error stays for the log: {pulled:?}");
        for (lang, said) in [("en", "The disk was disconnected."), ("it", "Il disco è stato scollegato.")] {
            assert_eq!(crate::i18n::I18n::new(lang).error(pulled.0, &pulled.1), said);
        }
        assert!(failing.1.ends_with("(os error 5)"), "a disk that fails, as before: {failing:?}");
    }

    /// D440 (Kubuntu, 27/12): a save on a stick pulled out failed about 0.3 s before the system let the
    /// disk go, and was said as of a disk that fails, in the words of the library. Its end waits for
    /// that, and holds no thread of the runtime meanwhile: here there is one only, and the disk goes
    /// by a task on it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_write_that_fails_before_its_stick_goes_says_so() {
        let dir = std::env::temp_dir().join(format!("eyecansee-goes-after-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("stick")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (looked, mut waits) = tokio::sync::mpsc::unbounded_channel();
        let (went, gone) = std::sync::mpsc::channel();
        let gone = Mutex::new(gone);
        let sys = crate::stick::pretend::on_disk(&dir.join("stick"), move |_| {
            looked.send(()).unwrap();
            gone.lock().unwrap().recv_timeout(crate::test_wait::limit(60)).expect("the runtime was held");
        });
        let (tx, rx) = tokio::sync::mpsc::channel(2);
        tx.try_send(Ok(Bytes::from_static(b"12345"))).unwrap();
        tx.try_send(Err(std::io::Error::from_raw_os_error(libc::EIO))).unwrap();
        let pull = async {
            waits.recv().await;
            crate::stick::pretend::gone_from(&sys);
            went.send(()).unwrap();
            std::future::pending::<()>().await;
        };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(async {
            tokio::select! {
                r = op.write_chunks("stick/new.jpg", 10, rx) => r,
                () = pull => unreachable!(),
            }
        });
        let left = dir.join("stick/new.jpg").exists();
        let _ = std::fs::remove_dir_all(&dir);
        let (id, detail) = r.unwrap_err();
        assert!(detail.contains("(os error 5)"), "the raw error stays for the log: {detail}");
        assert_eq!(crate::i18n::I18n::new("en").error(id, &detail), "The disk was disconnected.");
        assert!(!left, "what was written of it stays");
    }

    /// Audit F.11 (27/11): a phone gives a file's size in 32 bits, and one that does not tell the
    /// true size (mtp-rs asks it apart) leaves the largest, 4,294,967,295. A video of 5 GB from it
    /// was stopped at 4 GB, "longer than expected", and the copy broke off. That size tells
    /// nothing: the bytes are not checked against it. More than 4 GiB pass here, one MiB sent
    /// again and again, none of it held.
    #[test]
    fn a_full_32_bit_size_is_not_known() {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (mut out, relay) = sized("v.mp4", u32::MAX as u64, rx);
        let mib = Bytes::from(vec![0u8; 1 << 20]);
        let feed = async move {
            for _ in 0..4097 {
                if tx.send(Ok(mib.clone())).await.is_err() {
                    break;
                }
            }
        };
        let read = async {
            let (mut got, mut errors) = (0u64, Vec::new());
            while let Some(chunk) = out.recv().await {
                match chunk {
                    Ok(c) => got += c.len() as u64,
                    Err(e) => errors.push(e.to_string()),
                }
            }
            (got, errors)
        };
        let ((), (), (got, errors)) = tokio::runtime::Runtime::new().unwrap().block_on(async { tokio::join!(feed, relay, read) });
        assert!(errors.is_empty(), "{errors:?} after {got} bytes");
        assert_eq!(got, 4097 << 20);
    }
}
