//! Phones and cameras connected directly over MTP/PTP with `mtp-rs` (pure Rust), without going
//! through the desktop's mount: also on GNOME and KDE, where the phone is taken away from gvfs or
//! kiod (`release_from_desktop`), because gvfs is extremely slow in large folders.
//!
//! Paths as for the other sources: the root lists the device's storages
//! ("Internal shared storage/"), folders are below them. MTP works with numeric handles:
//! every listing remembers path → handle, and a path never seen is resolved by listing its parent.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use bytes::Bytes;
use mtp_rs::mtp::{MtpDevice, ObjectHandle, Storage};
use tokio::sync::OnceCell;

use crate::source::{self, Error, Listing, NOT_FOUND};

/// Hidden folder where a copy into the file's own folder is made (see `Phone::copy_inside`).
const COPY_DIR: &str = ".EyeCanSee-copy";
/// The phone answered a copy without making it.
const NOT_MADE: &str = "error-copy-not-made";
/// A file the phone may take longer to copy than mtp-rs waits (30 s): its events stop meanwhile
/// (`across::Quiet`); smaller ones, done in a few seconds, keep them.
pub(crate) const LONG_COPY: u64 = 32 << 20;

mod across;
mod aside;
mod busy;
mod cache;
mod dates;
mod download;
mod events;
mod gone;
mod left;
#[cfg(not(windows))]
mod leftover;
#[cfg(not(windows))]
mod let_go;
mod paced;
#[cfg(test)]
mod paced_tests;
mod part;
#[cfg(test)]
mod part_live;
#[cfg(test)]
mod probe;
mod refused;
mod remove;
#[cfg(test)]
mod sd_live;
mod storages;
pub(crate) mod turn;
#[cfg(test)]
mod two_phones;
mod undo;
#[cfg(test)]
pub(crate) use undo::NOT_MOVED;
mod unexplained;
#[cfg(test)]
pub(crate) mod unplugged;
mod unseen;
mod wait;
mod whole;
#[cfg(test)]
pub(crate) use across::alone_limit;
#[cfg(test)]
pub(crate) use cache::{READ, REFUSED};
#[cfg(all(test, not(windows)))]
pub(crate) use unexplained::LISTED_ONLY;
pub(crate) use {across::{stops, unanswering}, refused::{NAME_REFUSED, ends_badly, on_a_phone, typed_badly}, unexplained::UNEXPLAINED};
pub use across::{leave, leaving, stay, windows_gave_up};
use busy::Waiting;
use dates::{phone_modified, wire_date};
#[cfg(test)]
pub(crate) use busy::{TESTS, copying_for_tests};
pub use busy::{STALL_SECS, waiting, working, working_long};
pub use events::{Change, on_change, take_changes};
#[cfg(test)]
pub(crate) use events::push as pretend_change;
pub use left::{Tidied, at_exit};
pub(crate) use turn::in_words;

/// Device storages with the name shown as a folder.
type Storages = Vec<(String, Arc<Storage>)>;

pub struct Phone {
    serial: String,
    /// Opened on first use: opening is asynchronous and can fail (device busy).
    open: OnceCell<(MtpDevice, Storages)>,
    /// Shared with the events task (`events.rs`), which turns handles back into paths.
    handles: Arc<Mutex<HashMap<String, ObjectHandle>>>,
    /// Objects this app added or removed: their events are not news (`events::Own`).
    own: Arc<events::Own>,
    /// What it deleted a short while ago, not asked for (`gone.rs`).
    gone: gone::Gone,
    /// Dropped with the phone: the events task stops.
    _events: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// Folders whose every child is in `handles` (read with `names` or `walk`, or created here):
    /// a copy checks there whether a name is taken, without listing the folder again for each file
    /// (70 files were 70 ever longer listings).
    complete: Arc<Mutex<HashSet<String>>>,
    /// When each folder of `complete` was read, and how long its listing took (`whole.rs`).
    read_at: Mutex<HashMap<String, (std::time::Instant, std::time::Duration)>>,
    /// Objects added on the phone, told by their events, not known yet as ours (`events::settle`).
    added: events::Added,
    /// One request at a time, in order of arrival. mtp-rs serialises too, but its lock lets the
    /// task that just released it take it again: during a copy the listing of the destination
    /// waited until the copy ended (4 s for 77 files). Taken around single mtp-rs calls only,
    /// never across our own methods, which call one another.
    turn: tokio::sync::Mutex<()>,
    /// EyeCanSee is closing: no call takes the turn any more (`take_turn`, `let_go.rs`).
    closing: AtomicBool,
    /// One windowed download at a time. On Windows WPD keeps one open stream per phone and
    /// cannot seek: two downloads taking turns reopened the file at every window and re-read it
    /// from the start, each window slower than the last (POCO X7 Pro, 2026-10-28: 1.2 s to 3.7 s
    /// per 4 MB). Listings still pass between two windows of the same download.
    downloads: tokio::sync::Mutex<()>,
    /// Held by each move into a trash folder of the phone and by the removal of an empty folder,
    /// from before it is set aside to `DeleteObject`, which takes a folder whole (audit 6/12, F.2;
    /// `remove.rs`).
    pub(crate) trash_turn: tokio::sync::Mutex<()>,
    /// A read inside a file was slow (Windows, #71): the phone or its driver has no partial reads,
    /// so WPD read the file from the start up to there. Its videos are then copied whole.
    ranges_slow: AtomicBool,
    /// When its copies left after Cancel are looked at next (`left`): at its first listing, and
    /// again while one is kept; `None`, not in this session.
    tidy_at: Mutex<Option<std::time::Instant>>,
    /// How the files written to it go, in windows or in one piece (`paced`).
    ways: paced::Ways,
    /// Folders it did not make in this session, which it may list all the same (`unexplained`).
    not_made: Mutex<HashSet<String>>,
}

/// A read from this far into a file that takes longer than `RANGE_SLOW` means no partial reads.
const RANGE_FAR: u64 = 64 << 20;
const RANGE_SLOW: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether `e` says the phone is gone: the cable pulled, the phone locked or switched off "File
/// transfer". Windows (WPD) says it with ERROR_OPERATION_ABORTED when the phone goes away during
/// a transfer, then with 0x802a0002 (shut down already) at every call on that session; mtp-rs
/// 0.37.3 leaves both as `Other` (POCO X7 Pro, upload cut off, 2026-11-04; Redmi Note 9 Pro
/// unplugged while its copy was waited for, #354, 27/11). The others are the codes of winerror.h
/// that mean a device no longer there, as mtp-rs's own two (1617, 4319): ERROR_DEV_NOT_EXIST (55),
/// ERROR_NO_SUCH_DEVICE (433; the same phone taken away from Windows during a copy, 26/12) and
/// ERROR_DEVICE_NOT_CONNECTED (1167). Not those of a device that does not work or is not ready
/// (ERROR_GEN_FAILURE, ERROR_NOT_READY, ERROR_BAD_COMMAND): it may be there still.
fn gone(e: &mtp_rs::Error) -> bool {
    const CODES: [&str; 5] = ["0x800703e3", "0x802a0002", "0x80070037", "0x800701b1", "0x8007048f"];
    match e {
        mtp_rs::Error::Other { detail } => detail.strip_prefix("HRESULT ").is_some_and(|code| CODES.iter().any(|c| code.starts_with(c))),
        e => e.is_disconnected(),
    }
}

/// The phone's session broke: unplugged, or (Windows) its connection gone with the phone still
/// listed (#40).
pub const DISCONNECTED: &str = "error-phone-disconnected";

fn error(e: mtp_rs::Error) -> Error {
    let id = match e {
        _ if e.is_exclusive_access() => "error-device-busy",
        _ if gone(&e) => DISCONNECTED,
        // Also while the phone reconnects after switching to "File transfer": the UI retries.
        mtp_rs::Error::NoDevice => "error-no-device",
        // mtp-rs 0.36: refused before anything is sent (upload, new folder, rename); MTP names
        // hold 254 UTF-16 units, an emoji counts as two.
        mtp_rs::Error::NameTooLong { units } => return ("error-name-too-long", units.to_string()),
        // mtp-rs 0.40: an upload the phone took whole but never answered, which 0.38 gave as
        // `Timeout`: said as before. `NoAnswer`: also a fault of the link with the phone still
        // listed (`Phone::heard`).
        mtp_rs::Error::Timeout | mtp_rs::Error::NoAnswerAfterData | mtp_rs::Error::NoAnswer => "error-phone-timeout",
        // The phone answered DeviceBusy: Windows Photos importing from it (POCO X7 Pro, 2026-11-08).
        mtp_rs::Error::Busy => "error-phone-busy",
        // The storage is full, or the file is too big for it: the phone says the same for both
        // (`StoreFull`, `ObjectTooLarge`; a 4 GiB file to a FAT32 card, Redmi Note 9 Pro, 27/11).
        mtp_rs::Error::StorageFull => "error-phone-full",
        // A copy onto a name the folder has (mtp-rs 0.37.3): `copy_inside` avoids it.
        mtp_rs::Error::AlreadyExists => "error-phone-name-taken",
        _ => "error-detail",
    };
    (id, e.to_string())
}

mod release;
use release::{drop_stale_kiod, open};
pub use release::{allow_kiod, taken_from_gvfs};

/// While opening, an error with no message of its own means the phone is not ready yet: in
/// "charging only" a POCO X7 Pro gave "I/O error: hardware fault or protocol violation"
/// (Kubuntu 24.04 in a VM, 2026-10-25). The UI then says to choose "File transfer" and retries.
fn not_ready((id, detail): Error) -> Error {
    (if id == "error-detail" { "error-not-ready" } else { id }, detail)
}

/// A direct connection that failed for a reason of its own (not busy, not missing) while the
/// desktop has the same phone mounted: "error-use-mount" makes the UI switch to that mount
/// (`App::use_mount`), as the busy case does. Without the mount the phone may just be not ready.
fn after_open_failed((id, detail): Error, mounted: bool) -> Error {
    match id {
        "error-detail" if mounted => ("error-use-mount", detail),
        _ => not_ready((id, detail)),
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        if self.open.initialized() {
            drop_stale_kiod(&self.serial);
        }
    }
}

/// Phones in use, by serial: the clipboard can keep the source of a copy, and a second opening
/// of the same phone would find it busy.
static PHONES: Mutex<Vec<(String, Weak<Phone>)>> = Mutex::new(Vec::new());

impl Phone {
    pub fn new(serial: &str) -> Self {
        Self {
            serial: serial.to_string(),
            open: OnceCell::new(),
            handles: Arc::default(),
            own: Arc::default(),
            gone: Default::default(),
            _events: Mutex::new(None),
            complete: Arc::default(),
            read_at: Mutex::default(),
            added: Arc::default(),
            turn: tokio::sync::Mutex::const_new(()),
            closing: Default::default(),
            downloads: tokio::sync::Mutex::const_new(()),
            trash_turn: tokio::sync::Mutex::const_new(()),
            ranges_slow: Default::default(),
            tidy_at: Mutex::new(Some(std::time::Instant::now())),
            ways: Default::default(),
            not_made: Default::default(),
        }
    }

    /// Which phone this is, also once connected again (`open_copy`).
    pub(crate) fn serial(&self) -> &str {
        &self.serial
    }

    /// The phone already in use with this serial, or a new one.
    pub fn shared(serial: &str) -> Arc<Phone> {
        let mut phones = PHONES.lock().unwrap();
        phones.retain(|(_, p)| p.strong_count() > 0);
        if let Some(p) = phones.iter().find(|(s, _)| s == serial).and_then(|(_, p)| p.upgrade()) {
            return p;
        }
        let p = Arc::new(Phone::new(serial));
        phones.push((serial.to_string(), Arc::downgrade(&p)));
        p
    }

    /// After the phone `serial` was disconnected: the next `shared` opens it anew instead of handing
    /// out the session that broke, which whoever still holds it keeps (on Windows the open viewer
    /// keeps it while the phone list does not lose the phone).
    pub fn forget(serial: &str) {
        PHONES.lock().unwrap().retain(|(s, _)| s != serial);
    }

    /// `forget`, only while the phone in use with its serial is this session: one opened anew
    /// meanwhile ("Try again") stays (#40).
    pub fn forget_session(self: &Arc<Self>) {
        PHONES.lock().unwrap().retain(|(s, p)| *s != self.serial || !std::ptr::eq(p.as_ptr(), Arc::as_ptr(self)));
    }

    fn open_failed(&self, e: Error) -> Error {
        log!("phone {}: direct open failed: {} ({})", self.serial, e.0, e.1);
        after_open_failed(e, crate::devices::gvfs_mount(&self.serial).is_some())
    }

    async fn storages(&self) -> Result<&[(String, Arc<Storage>)], Error> {
        let (_, storages) = self
            .open
            .get_or_try_init(|| async {
                #[cfg(test)]
                if let Some(e) = unplugged::shut(&self.serial) {
                    return Err(e);
                }
                let t = std::time::Instant::now();
                // Opening stalls too while WPD does; no file to name yet.
                let _waiting = Waiting::start(&self.serial, "open", "");
                let device = open(&self.serial).await.map_err(|e| self.open_failed(e))?;
                log!("phone {} opened in {:.2} s", self.serial, t.elapsed().as_secs_f32());
                let found = device.storages().await.map_err(|e| not_ready(error(e)))?;
                log!("phone {} storages in {:.2} s", self.serial, t.elapsed().as_secs_f32());
                let names = storages::storage_names(&found.iter().map(|s| (s.info().description.clone(), s.id().0)).collect::<Vec<_>>());
                let storages: Vec<_> = names.into_iter().zip(found.into_iter().map(Arc::new)).collect();
                // Phone locked or in "charging only": it opens but exposes no storage.
                if storages.is_empty() {
                    return Err(("error-no-storage", self.serial.clone()));
                }
                let watch = events::Watch { serial: self.serial.clone(), device: device.clone(), handles: self.handles.clone(), complete: self.complete.clone(), own: self.own.clone(), added: self.added.clone() };
                *self._events.lock().unwrap() = Some(events::start(watch));
                Ok::<_, Error>((device, storages))
            })
            .await?;
        Ok(storages)
    }

    /// Storage and handle of a folder or file; `None` = root of the storage.
    async fn locate(&self, path: &str) -> Result<(Arc<Storage>, Option<ObjectHandle>), Error> {
        let trimmed = path.trim_end_matches('/');
        let (storage, rest) = storages::find(self.storages().await?, path).ok_or((NOT_FOUND, path.to_string()))?;
        let storage = storage.clone();
        if rest.is_empty() {
            return Ok((storage, None));
        }
        let cached = |p: &str| self.handles.lock().unwrap().get(p).copied();
        let handle = match cached(path) {
            Some(h) => h,
            None if self.just_gone(path) => return Err((NOT_FOUND, path.to_string())),
            None => {
                // Never seen: list the parent, which records it.
                Box::pin(self.list(&source::parent(trimmed))).await?;
                cached(path).ok_or((NOT_FOUND, path.to_string()))?
            }
        };
        Ok((storage, Some(handle)))
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        let mut listing = Listing::default();
        if dir.is_empty() {
            listing.dirs = self.storages().await?.iter().map(|(name, _)| format!("{name}/")).collect();
            return Ok(listing);
        }
        let began = std::time::Instant::now();
        let (storage, handle) = self.locate(dir).await?;
        let located = began.elapsed().as_secs_f32();
        cache::read(dir);
        // Before the folder is asked: what was over by now (`part::left_behind`).
        let ended = part::ended();
        // Hidden items too are remembered: `locate` finds them (the files of an interrupted "Save").
        let objects = self.queued_on("list", dir, handle.unwrap_or(ObjectHandle::ROOT), self.children(dir, &storage, handle)).await;
        // Every listing, not only the slow calls of `queued`: DCIM once took 40 s and the log
        // told nothing of it (TD6). The answer has the wait for the phone's turn in it.
        let took = began.elapsed().as_secs_f32();
        let what = objects.as_ref().map_or_else(|e| format!("ERROR {e}"), |o| format!("{} items", o.len()));
        log!("phone {}: list {dir}: {what} in {took:.2} s (folder found in {located:.2} s, answer in {:.2} s)", self.serial, took - located);
        let objects = objects.map_err(error)?;
        #[cfg(test)]
        part::answered(dir).await;
        let (mut found, mut parts) = (Vec::new(), Vec::new());
        for o in objects {
            let path = cache::child(dir, &o.filename, o.is_folder());
            found.push((path.clone(), o.handle));
            let modified = o.modified.map(phone_modified).unwrap_or_default();
            if !o.is_folder() && part::is_part(&o.filename) {
                parts.push((source::File { path: path.clone(), size: o.size, modified: modified.clone() }, o.handle));
            }
            listing.add(path, &o.filename, o.is_folder(), o.size, modified, true);
        }
        let stale = aside::left_behind(dir, found.iter().map(|(p, _)| source::name(p.trim_end_matches('/'))));
        let set_aside = remove::left_aside(&found);
        if let Some(tmp) = stale {
            let r = self.delete(&tmp).await;
            log!("phone {}: {tmp:?} left by a copy broken off, deleted: {r:?}", self.serial);
        }
        let named = self.tidy_parts(&storage, parts, ended).await;
        if self.put_right(dir, &set_aside).await || named {
            return Box::pin(self.list(dir)).await;
        }
        listing.sort();
        Ok(listing)
    }

    pub async fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.read_with("read", path, |s, h| async move { s.download_to_vec(h).await }).await
    }

    /// `len` bytes from `offset` (MTP GetPartialObject64).
    pub async fn read_range(&self, path: &str, offset: u64, len: u32) -> Result<Vec<u8>, Error> {
        let start = std::time::Instant::now();
        let r = self.read_with("read_range", path, |s, h| async move { s.read_range(h, offset, len).await }).await;
        // A partial read takes 0.16 s for 4 MB anywhere in a 1 GB file; reading up to the offset
        // took 16.6 s at the middle (POCO X6 Pro, mtp-rs 0.38.1). Waiting behind other calls
        // counts too: a busy phone at worst goes back to whole copies, as before.
        if cfg!(windows) && offset >= RANGE_FAR && start.elapsed() > RANGE_SLOW && !self.ranges_slow.swap(true, Ordering::Relaxed) {
            log!("phone {}: read at {offset} of {path} took {:.1} s: no partial reads, videos copied whole", self.serial, start.elapsed().as_secs_f32());
        }
        r
    }

    /// Whether a read inside a file was slow (`read_range`).
    pub fn ranges_slow(&self) -> bool {
        self.ranges_slow.load(Ordering::Relaxed)
    }

    /// The thumbnail the phone made for the file (MTP GetThumb): a video's still without reading
    /// the video.
    pub async fn thumbnail(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.read_with("thumbnail", path, |s, h| async move { s.thumbnail(h).await }).await
    }

    async fn read_with<F, Fut>(&self, what: &str, path: &str, read: F) -> Result<Vec<u8>, Error>
    where
        F: Fn(Arc<Storage>, ObjectHandle) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, mtp_rs::Error>>,
    {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        match self.queued_on(what, path, handle, read(storage, handle)).await {
            // Android can renumber handles during the session: list again and retry once.
            Err(e) if e.is_stale_handle() => {
                // Not for a file deleted while this read waited: replaced, it is read anew.
                if !self.dead(path, handle) {
                    self.forget_all();
                }
                let (storage, handle) = self.locate(path).await?;
                let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
                self.queued_on(what, path, handle, read(storage, handle)).await.map_err(error)
            }
            r => r.map_err(error),
        }
    }

    /// Deletes for good (a folder with what is inside it: `DeleteObject` on a folder is recursive on
    /// Android 16/HyperOS [Unverified on other versions]).
    pub async fn delete(&self, path: &str) -> Result<(), Error> {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        #[cfg(test)]
        cache::delete_refused(path)?;
        self.delete_object(&storage, path, handle).await?;
        cache::unread(&mut self.complete.lock().unwrap(), path);
        Ok(())
    }

    /// The whole new file `new` (a hidden name next to it) takes the place of `path`: `path` is
    /// deleted first, as MTP has no replace (Android refuses a name taken; other devices
    /// [Unverified]). If that fails the new file goes and `path` stays; if the rename fails, the
    /// new file waits under its hidden name and takes the free name when the folder is read again
    /// (`Store::recover`).
    pub async fn put_in_place(&self, new: &str, path: &str) -> Result<(), Error> {
        match self.delete(path).await {
            Err(e) if e.0 != NOT_FOUND => {
                let _ = self.delete(new).await;
                return Err(e);
            }
            _ => {}
        }
        self.rename(new, source::name(path)).await.inspect_err(|e| log!("save {path:?}: the new file stays as {new:?}: {e:?}"))
    }

    /// Names of everything in a folder, of any type and hidden ones too: `list` keeps only images.
    pub async fn names(&self, dir: &str) -> Result<HashSet<String>, Error> {
        Ok(self.kinds(dir).await?.into_iter().map(|(n, _)| n).collect())
    }

    /// `names`, each with whether it is a folder, from the same listing (`Store::entries`).
    pub async fn kinds(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        Ok(self.stamps(dir).await?.into_iter().map(|(name, folder, _)| (name, folder)).collect())
    }

    /// `kinds`, each with the size and the date of that listing (`Store::listed`); a storage has none.
    pub(crate) async fn stamps(&self, dir: &str) -> Result<Vec<source::stamp::Listed>, Error> {
        let stamp = |size, modified| source::stamp::Stamp { size, modified };
        // An object of someone else told before this listing: the folder read now stays read whole.
        self.settle();
        #[cfg(test)]
        cache::LISTED.with(|n| n.set(n.get() + 1));
        if dir.is_empty() {
            return Ok(self.storages().await?.iter().map(|(n, _)| (n.clone(), true, stamp(None, String::new()))).collect());
        }
        let (storage, handle) = self.locate(dir).await?;
        cache::read(dir);
        let t = std::time::Instant::now();
        let objects = self.queued("names", dir, self.children(dir, &storage, handle)).await.map_err(error)?;
        self.read_whole(dir, t.elapsed());
        let listed = |o: mtp_rs::mtp::ObjectInfo| (o.is_folder(), stamp(Some(o.size), o.modified.map(phone_modified).unwrap_or_default()), o.filename);
        Ok(objects.into_iter().map(listed).map(|(folder, stamp, name)| (name, folder, stamp)).collect())
    }

    /// `move_into`, with the item and its storage kept in `renamed` once renamed in place.
    async fn move_renamed(&self, path: &str, to_dir: &str, new_name: &str, renamed: &Mutex<Option<(Arc<Storage>, ObjectHandle)>>) -> Result<(), Error> {
        // A folder to the other storage is refused at once: the phone would copy it whole inside
        // one call, longer than the 30 s mtp-rs waits for its answer, and the late answer then
        // leaves every next call waiting, Cancel too (Redmi Note 9 Pro, 152 photos, 690 MB, to its
        // SD card, 25/11/2026). The caller copies it file by file and deletes it (`paste`).
        if path.ends_with('/') && across(path, to_dir) {
            return Err((NOT_MADE, path.to_string()));
        }
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        // The destination's storage is given to the phone: without it, the storage the item
        // comes from (a move to the memory card ended up on the internal storage, audit 2.7).
        let (to, folder) = match self.locate(to_dir).await {
            Ok((to, Some(h))) => (to, h),
            // The top of a storage (restoring from its trash): it has no handle of its own.
            Ok((to, None)) => (to, ObjectHandle::ROOT),
            Err(_) => {
                let (to, parent) = self.locate(&source::parent(to_dir)).await?;
                let h = self.queued("create_folder", to_dir, self.marked(to.create_folder(parent, source::name(to_dir)))).await.map_err(error)?;
                self.handles.lock().unwrap().insert(to_dir.to_string(), h);
                (to, h)
            }
        };
        let size = self.size_across(path, (&storage, handle), &to).await?;
        let quiet = size.map(|_| self.quiet());
        across::stay();
        self.own.mark(handle);
        if new_name != source::name(path) {
            self.give_name((&storage, handle), path, new_name).await?;
            *renamed.lock().unwrap() = Some((storage.clone(), handle));
        }
        let began = std::time::Instant::now();
        match (self.queued_kept(crate::watch::move_call(size.is_some()), path, storage.move_object(handle, folder, Some(to.id()))).await, size) {
            // To the other storage, past the 30 s mtp-rs waits: the phone is still moving it.
            ((Err(mtp_rs::Error::Timeout), turn), Some(size)) => {
                self.finished_by_phone(("move", began, turn), path, (&to, folder), (new_name, size, None), Some((&storage, handle))).await.map_err(|e| across::kept_quiet(e, quiet))?;
            }
            ((r, _), _) => r.map_err(error)?,
        }
        self.went(path, None);
        let mut complete = self.complete.lock().unwrap();
        cache::unread(&mut complete, path);
        complete.remove(to_dir);
        complete.remove(&source::parent(path));
        Ok(())
    }

    /// Never onto a name already in the folder (MTP has no replace: Android refuses it, other
    /// devices [Unverified]): `error-exists`. The folder is listed for it only the first time
    /// (`taken`). Not to a name that ends with a dot or a blank (`named`).
    pub async fn rename(&self, path: &str, new_name: &str) -> Result<(), Error> {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        let to = format!("{}{new_name}", source::parent(path));
        if self.taken(&to).await? || self.taken(&format!("{to}/")).await? {
            return Err(("error-exists", to));
        }
        self.named(&to, Some(path)).await?;
        // Only once the name is free: a rename refused keeps the record of a copy left there
        // (audit 6/12 T.5).
        left::taken(&self.serial, &to);
        self.back(&to);
        self.own.mark(handle);
        self.give_name((&storage, handle), path, new_name).await?;
        // The folder's paths below it are stale too: the cache fills again at the next listing.
        // A file leaves its folder's cache complete, nothing else changed there: a paste over
        // many files renames each one (#90).
        let mut handles = self.handles.lock().unwrap();
        cache::forget(&mut handles, path);
        if path.ends_with('/') {
            drop(handles);
            let mut complete = self.complete.lock().unwrap();
            cache::unread(&mut complete, path);
            complete.remove(&source::parent(path));
        } else {
            handles.insert(to, handle);
        }
        Ok(())
    }

    pub async fn size(&self, path: &str) -> Result<u64, Error> {
        self.size_and_date_of(path).await.map(|(size, _)| size)
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too (`transfer::place`),
    /// folders before what they contain: path and size (folders end in "/"). The names of each
    /// folder are remembered inside the phone's turn (`children`), as a listing's.
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        self.walk_below(dir, dir, p).await
    }

    /// `walk` of `dir`, `top` or a folder below it: no deeper than on a server (`source::too_deep`,
    /// audit 30/12 T30c.2), as each folder more is a call inside another.
    async fn walk_below(&self, top: &str, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        source::too_deep(top, dir)?;
        if p.cancel.load(Ordering::Relaxed) {
            return Err(("error-cancelled", String::new()));
        }
        // Shown while waiting: a folder of thousands of files can take long to list.
        *p.current.lock().unwrap() = dir.to_string();
        let (storage, handle) = self.locate(dir).await?;
        cache::read(dir);
        let t = std::time::Instant::now();
        let objects = self.queued("walk", dir, self.children(dir, &storage, handle)).await.map_err(error)?;
        p.found.fetch_add(objects.len(), Ordering::Relaxed);
        self.read_whole(dir, t.elapsed());
        #[cfg(test)]
        part::answered(dir).await;
        let mut found = Vec::new();
        for o in objects {
            let path = cache::child(dir, &o.filename, o.is_folder());
            if o.is_folder() {
                found.push((path.clone(), 0));
                found.extend(Box::pin(self.walk_below(top, &path, p)).await?);
            } else {
                p.dates.saw(&path, &o.modified.map(phone_modified).unwrap_or_default());
                found.push((path, o.size));
            }
        }
        Ok(found)
    }

    /// Whether `path` was there when its folder was last read, and is not gone since: the phone is
    /// not asked. Any call about a path not known lists its whole folder (`locate`).
    pub fn known(&self, path: &str) -> bool {
        self.handles.lock().unwrap().contains_key(path)
    }

    /// Is there an item named `path`? An answer that does not come counts as no.
    pub async fn exists(&self, path: &str) -> bool {
        self.taken(path).await.unwrap_or(false)
    }

    /// Is there an item at `path`? Lists its folder only the first time.
    async fn taken(&self, path: &str) -> Result<bool, Error> {
        let dir = source::parent(path);
        if !self.whole(&dir) {
            self.names(&dir).await?;
        }
        Ok(self.handles.lock().unwrap().contains_key(path))
    }

    /// Nothing at `path`, a name a paste saw free; an item that took it meanwhile is never
    /// replaced: "already exists", as on this computer (Q42, `transfer::claim`). Also one with
    /// other capitals, which Android takes for the same file [Inference from its sources] (#422);
    /// not in `taken`, where a rename that changes only the capitals must go on.
    pub async fn still_free(&self, path: &str) -> Result<(), Error> {
        let taken = self.taken(path).await? || cache::same_name(&self.handles.lock().unwrap(), &source::parent(path), source::name(path));
        match taken {
            true => Err(("error-exists", source::name(path).to_string())),
            false => Ok(()),
        }
    }

    /// The folders read whole, once the objects added meanwhile are told from ours (`events::settle`).
    pub(super) fn settle(&self) {
        events::settle(&self.own, &self.complete, &self.added);
    }

    /// Creates a folder whose parent exists; nothing if it is already there. Not one whose name ends
    /// with a dot or a blank (`named`).
    pub async fn create_dir(&self, dir: &str) -> Result<(), Error> {
        if self.taken(dir).await? {
            return Ok(());
        }
        self.named(dir, None).await?;
        let (storage, parent) = self.locate(&source::parent(dir)).await?;
        // Refused, a folder stays in the phone's listings, so its name is asked first, as a file's,
        // and so is a place too far down (CARFAN).
        if part::asked_first(dir) {
            self.takes_name((&storage, parent), dir).await?;
        }
        let made = self.queued("create_folder", dir, self.marked(storage.create_folder(parent, source::name(dir)))).await;
        #[cfg(test)]
        let made = unexplained::answer(dir, made);
        let h = match made {
            Ok(h) => h,
            Err(e) => return self.folder_not_made(dir, error(e)).await,
        };
        self.not_made.lock().unwrap().remove(dir);
        self.handles.lock().unwrap().insert(dir.to_string(), h);
        self.read_whole(dir, std::time::Duration::ZERO);
        Ok(())
    }

    /// Copies a file inside the phone, without passing through the computer (MTP `CopyObject`),
    /// replacing an item with the same name. A copy keeps the source's name, and Android cannot
    /// copy onto a name the folder already has: in its own folder it answers "done" without making
    /// the copy ("Failed to end copy object", POCO X7 Pro, 2026-10-30), in another folder it writes
    /// the source over the file there without shortening it (its tail stays) and, through WPD,
    /// mtp-rs 0.36 handed back that file, which the rename after it renamed: "Keep both" ruined the
    /// file already there (seen on the POCO X7 Pro on Windows, 2026-11-04; Android's bug, mtp-rs #59,
    /// refused with `AlreadyExists` since 0.37.3). So whenever the name is taken there the copy is
    /// made in a hidden folder next to it and moved in with its new name.
    /// Replacing an item: the copy is made under the hidden name of a "Save" (`save_names`) and
    /// takes the item's place only once whole (`put_in_place`): until then the item stays, and a
    /// copy that fails leaves it as it was (issue #91; it was deleted first up to 0.76.1).
    /// `cancel` set while the phone copied: it ends the file all the same, then the copy made is
    /// deleted where it is and the error is "cancelled" (`undo`, #354).
    pub async fn copy_inside(&self, path: &str, dest: &str, cancel: &AtomicBool) -> Result<(), Error> {
        let there = self.taken(dest).await?;
        left::taken(&self.serial, dest);
        if there {
            // `Store::recover`, at a listing meanwhile, would delete the new file next to its item.
            let _saving = crate::save_lock::saving_on_phone(self, dest);
            return self.copy_over(path, dest, cancel).await;
        }
        self.copy_free(path, dest, cancel).await
    }

    /// `path` copied as `dest`, a name just seen free: looked at again before the copy takes it.
    async fn copy_free(&self, path: &str, dest: &str, cancel: &AtomicBool) -> Result<(), Error> {
        self.named(dest, Some(path)).await?;
        let dir = source::parent(dest);
        if !self.clash(path, &dir).await? {
            let h = self.copy_object(path, &dir, cancel).await?;
            let place = async {
                if source::name(dest) != source::name(path) {
                    let named = async {
                        self.not_come(dest).await?;
                        self.give_name((&*self.storage_of(path).await?, h), dest, source::name(dest)).await
                    };
                    if let Err(e) = named.await {
                        if !across::unanswering(&e) {
                            self.remove_copy(&dir, source::name(path), h).await?;
                        }
                        return Err(e);
                    }
                }
                self.handles.lock().unwrap().insert(dest.to_string(), h);
                Ok(())
            };
            return undo::finish(cancel.load(Ordering::Relaxed), self.remove_copy(&dir, source::name(path), h), place).await;
        }
        self.copy_aside(path, dest, cancel).await
    }

    /// `path` copied over the item `dest`: whole under its hidden name first, then in its place.
    async fn copy_over(&self, path: &str, dest: &str, cancel: &AtomicBool) -> Result<(), Error> {
        let new = source::save_names(dest).0;
        // Left by a copy or a save cut short, next to its item: never the whole one.
        if self.taken(&new).await? {
            self.delete(&new).await?;
        }
        // Cancelled: the copy went with the hidden folder, and the item stays.
        self.copy_aside(path, &new, cancel).await?;
        // Changed since the answer, the item stays (INCSOS).
        let now = async { self.size_and_date_of(dest).await.map(|(size, modified)| source::stamp::Stamp { size: Some(size), modified }) };
        if let Err(e) = crate::replace::seen::asked().still(dest, now).await {
            let _ = self.delete(&new).await;
            return Err(e);
        }
        self.put_in_place(&new, dest).await
    }

    /// `path` copied in the hidden folder next to `dest` and moved in as `dest`, a free name.
    async fn copy_aside(&self, path: &str, dest: &str, cancel: &AtomicBool) -> Result<(), Error> {
        let dir = source::parent(dest);
        // Left over from a copy broken off: what is in it is ours, and a copy is found there by name.
        let tmp = format!("{dir}{COPY_DIR}/");
        let _in_use = aside::InUse::start(&dir);
        if self.taken(&tmp).await? {
            self.delete(&tmp).await?;
        }
        self.create_dir(&tmp).await?;
        let copied = async {
            let h = self.copy_object(path, &tmp, cancel).await?;
            // The copy must be there under that handle before it is moved.
            let name = source::name(path);
            if !self.names(&tmp).await?.contains(name) || self.handles.lock().unwrap().get(&format!("{tmp}{name}")) != Some(&h) {
                return Err((NOT_MADE, path.to_string()));
            }
            let made = format!("{tmp}{name}");
            let moved = async {
                self.not_come(dest).await?;
                // Asked after the last `settle`: an object of someone else told meanwhile still
                // leaves the folder unread at the next one.
                let whole = self.complete.lock().unwrap().contains(&dir);
                self.move_into(&made, &dir, source::name(dest)).await?;
                self.moved_in(whole, &dir, dest, h);
                Ok(())
            };
            undo::finish(cancel.load(Ordering::Relaxed), self.remove_copy(&tmp, name, h), moved).await
        }
        .await;
        // Not from a phone that answers nothing now: the folder is left for the next copy here.
        let gone = match &copied {
            Err(e) if across::unanswering(e) => Ok(()),
            _ => self.delete(&tmp).await,
        };
        copied.and(gone)
    }

    async fn storage_of(&self, path: &str) -> Result<Arc<Storage>, Error> {
        Ok(self.locate(path).await?.0)
    }

    /// `call`, which creates an object, with the object marked as ours as soon as it is there:
    /// its ObjectAdded event changes nothing (`events::Own`).
    async fn marked(&self, call: impl std::future::Future<Output = Result<ObjectHandle, mtp_rs::Error>>) -> Result<ObjectHandle, mtp_rs::Error> {
        let r = call.await;
        if let Ok(h) = &r {
            self.own.mark(*h);
        }
        r
    }

    /// Does the folder exist? (for cache maintenance). Answered from memory once the folder was
    /// read (`locate`): it does not say whether the phone is still there (`stops`, P267).
    pub async fn check_dir(&self, dir: &str) -> Result<(), Error> {
        if dir.is_empty() { Ok(()) } else { self.locate(dir).await.map(|_| ()) }
    }
}

/// Whether `path` and the folder `to_dir` of a phone are on two different storages: the first
/// part of a phone's path is its storage.
fn across(path: &str, to_dir: &str) -> bool {
    path.split('/').next() != to_dir.split('/').next()
}

#[cfg(test)]
mod tests {

    /// Audit 2.13: a phone's date without a time zone (what phones write) is part of the key of
    /// its thumbnails (`File::modified`). Read in the computer's time zone, the same photo had
    /// another key once the zone changed (a laptop on a journey): no thumbnail of the phone
    /// matched any more, and the maintenance read every photo and video of the phone again,
    /// whole. The key must be the same in any zone; a date with its zone stays an instant.
    #[test]
    fn phone_date_key_ignores_the_time_zone() {
        use jiff::tz::{Offset, TimeZone};
        let taken = mtp_rs::DateTime::new(2026, 11, 24, 10, 30, 5).unwrap();
        let rome = TimeZone::fixed(Offset::constant(1));
        let new_york = TimeZone::fixed(Offset::constant(-5));
        let key = super::phone_modified(taken);
        assert_eq!(key, "2026-11-24T10:30:05");
        // Shown and sorted in the computer's zone: the phone's clock time, whatever the zone.
        let at = |tz: &TimeZone| crate::human::parse_modified_in(&key, tz).unwrap().to_zoned_datetime(tz.clone()).datetime();
        let clock = jiff::civil::date(2026, 11, 24).at(10, 30, 5, 0);
        assert_eq!((at(&rome), at(&new_york)), (clock, clock));
        assert_eq!(crate::human::parse_modified_in(&key, &rome).unwrap().as_second(), 1795516205 - 3600);
        let utc = taken.with_offset(mtp_rs::UtcOffset::UTC);
        assert_eq!(super::phone_modified(utc), "1795516205");
    }

    #[test]
    fn windows_abort_is_disconnected() {
        let other = |d: &str| super::error(mtp_rs::Error::Other { detail: d.into() }).0;
        assert_eq!(other("HRESULT 0x800703e3: Operazione di I/O terminata"), "error-phone-disconnected");
        assert_eq!(other("HRESULT 0x802a0002: shut down"), "error-phone-disconnected");
        for (code, what) in [(55, "ERROR_DEV_NOT_EXIST"), (433, "ERROR_NO_SUCH_DEVICE"), (1167, "ERROR_DEVICE_NOT_CONNECTED")] {
            assert_eq!(other(&format!("HRESULT {:#010x}: made up", 0x8007_0000u32 | code)), "error-phone-disconnected", "{what}");
        }
        for (code, what) in [(21, "ERROR_NOT_READY"), (22, "ERROR_BAD_COMMAND"), (31, "ERROR_GEN_FAILURE"), (87, "ERROR_INVALID_PARAMETER")] {
            assert_eq!(other(&format!("HRESULT {:#010x}: made up", 0x8007_0000u32 | code)), "error-detail", "{what}");
        }
        assert_eq!(other("HRESULT 0x80004005: made up"), "error-detail", "E_FAIL");
    }

    /// Prova W5 on Windows (27/11): a 4 GiB file from the computer to the phone's FAT32 card ended
    /// with "storage full", mtp-rs's English, as the detail of the error. The phone says the same
    /// for a storage that is full and for a file too big for it (`StoreFull`, `ObjectTooLarge`):
    /// both in the user's language.
    #[test]
    fn a_file_the_storage_does_not_take_is_said_in_the_users_language() {
        assert_eq!(super::error(mtp_rs::Error::StorageFull).0, "error-phone-full");
    }

    /// MT41: a copy to a phone carries its original's date in UTC, on Linux and on Windows, where
    /// mtp-rs 0.39 gives it to WPD; a date WPD refuses (before 1900) goes as none, so the copy is
    /// made, dated today, instead of failing.
    #[test]
    fn a_copy_carries_its_date_in_utc_but_none_windows_refuses() {
        use std::time::{Duration, UNIX_EPOCH};
        let at = |s: i64| if s >= 0 { UNIX_EPOCH + Duration::from_secs(s as u64) } else { UNIX_EPOCH - Duration::from_secs(s.unsigned_abs()) };
        let d = super::wire_date(at(1_752_574_830)).unwrap();
        assert_eq!((d.year, d.month, d.day, d.hour, d.minute, d.second), (2025, 7, 15, 10, 20, 30));
        assert_eq!(d.offset, Some(mtp_rs::UtcOffset::UTC));
        assert!(super::wire_date(at(-2_208_988_800)).is_none(), "1/1/1900: WPD refuses it");
        assert!(super::wire_date(at(-2_208_902_400)).is_some(), "2/1/1900");
        assert!(super::wire_date(at(253_402_300_800)).is_none(), "year 10000");
    }

    /// mtp-rs 0.40 says with `NoAnswerAfterData` an upload the phone took whole and never
    /// answered, which 0.38 said with `Timeout`: the same words in the user's language, not
    /// mtp-rs's English.
    #[test]
    fn an_upload_never_answered_is_said_as_a_phone_that_stopped_answering() {
        assert_eq!(super::error(mtp_rs::Error::NoAnswerAfterData).0, "error-phone-timeout");
        assert_eq!(super::error(mtp_rs::Error::Timeout).0, "error-phone-timeout");
    }

    #[test]
    fn forget_opens_anew() {
        let a = super::Phone::shared("FORGET-TEST");
        assert!(std::sync::Arc::ptr_eq(&a, &super::Phone::shared("FORGET-TEST")));
        super::Phone::forget("FORGET-TEST");
        assert!(!std::sync::Arc::ptr_eq(&a, &super::Phone::shared("FORGET-TEST")));
    }

    /// #40: the session that broke forgotten (`forget_session`), the phone opened anew; the old
    /// session forgotten again (a late reading of the folder) leaves the new one in use.
    #[test]
    fn forget_session_keeps_one_opened_anew() {
        let old = super::Phone::shared("FORGET-SESSION-TEST");
        old.forget_session();
        let new = super::Phone::shared("FORGET-SESSION-TEST");
        assert!(!std::sync::Arc::ptr_eq(&old, &new));
        old.forget_session();
        assert!(std::sync::Arc::ptr_eq(&new, &super::Phone::shared("FORGET-SESSION-TEST")), "the session opened anew forgotten");
    }

    use super::*;

    /// A folder moved to the other storage is copied and deleted instead (see `move_into`).
    #[test]
    fn folders_across_storages() {
        assert!(across("Internal storage/DCIM/Bing/", "SD card/DCIM/"));
        assert!(across("Internal storage/DCIM/Bing/", "SD card/"));
        assert!(!across("Internal storage/DCIM/Bing/", "Internal storage/Pictures/"));
        assert!(!across("SD card/a/", "SD card/"));
    }

    #[test]
    fn open_failure_ids() {
        let e = |id: &'static str| (id, "detail".to_string());
        assert_eq!(after_open_failed(e("error-detail"), true), ("error-use-mount", "detail".into()));
        assert_eq!(after_open_failed(e("error-detail"), false).0, "error-not-ready");
        assert_eq!(after_open_failed(e("error-device-busy"), true).0, "error-device-busy");
        assert_eq!(after_open_failed(e("error-no-device"), true).0, "error-no-device");
        assert_eq!(after_open_failed(e("error-device-kde"), true).0, "error-device-kde");
        assert_eq!(error(mtp_rs::Error::NameTooLong { units: 255 }), ("error-name-too-long", "255".into()));
    }

    /// The events of a real phone while something changes on it, with the seconds since the start:
    /// `EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>] [EYECANSEE_EVENTS_SECS=60] cargo test --release mtp_events_live -- --ignored --nocapture`
    /// (the folder is listed first, so its files have a path; default the first storage's DCIM/Camera/).
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_events_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let secs = std::env::var("EYECANSEE_EVENTS_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            let dir = std::env::var("EYECANSEE_MTP_DIR").unwrap_or_else(|_| format!("{}DCIM/Camera/", root.dirs[0]));
            let l = phone.list(&dir).await.unwrap();
            println!("{dir}: {} files, waiting {secs} s for events", l.files.len());
            let t = std::time::Instant::now();
            while t.elapsed().as_secs() < secs {
                for (s, c) in take_changes() {
                    println!("{:7.2} s  {s} {c:?}", t.elapsed().as_secs_f32());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
    }

    /// Test on a real phone, not mounted by the desktop:
    /// `EYECANSEE_MTP=<serial> cargo test mtp_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            println!("root: {:?}", root.dirs);
            let first = &root.dirs[0];
            let t = std::time::Instant::now();
            let l = phone.list(first).await.unwrap();
            println!("{first}: {:?} in {:?}", l.dirs, t.elapsed());
            let camera = format!("{first}DCIM/Camera/");
            let t = std::time::Instant::now();
            match phone.list(&camera).await {
                Ok(l) => {
                    println!("{camera}: {} files in {:?}", l.files.len(), t.elapsed());
                    for f in l.files.iter().take(3) {
                        println!("  {} {} bytes, modified {:?}", f.path, f.size, f.modified);
                    }
                    let t = std::time::Instant::now();
                    let mut bytes = 0;
                    for f in &l.files {
                        bytes += phone.read(&f.path).await.unwrap().len();
                    }
                    println!("read {bytes} bytes in {:?}", t.elapsed());
                    // The path of a copy (`Store::send_chunks`): all the files, then the biggest alone.
                    let biggest = l.files.iter().max_by_key(|f| f.size).unwrap();
                    // A listing while a download is half way: it must get in between two windows.
                    let during = async {
                        let mut d = phone.download(&biggest.path).await.unwrap();
                        while let Some(w) = phone.next_chunk(&mut d).await {
                            w.unwrap();
                        }
                    };
                    let listing = async {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        let t = std::time::Instant::now();
                        phone.list(first).await.unwrap();
                        t.elapsed()
                    };
                    let both = tokio::time::timeout(std::time::Duration::from_secs(60), async { tokio::join!(during, listing) });
                    println!("listing during a download: {:?}", both.await.expect("download and listing stuck").1);
                    for (what, files) in [("all", l.files.iter().collect::<Vec<_>>()), ("biggest", vec![biggest])] {
                        let t = std::time::Instant::now();
                        let mut bytes = 0;
                        for f in files {
                            let mut d = phone.download(&f.path).await.unwrap();
                            while let Some(w) = phone.next_chunk(&mut d).await {
                                bytes += w.unwrap().len();
                            }
                        }
                        println!("download {what}: {bytes} bytes in {:?}", t.elapsed());
                    }
                }
                Err(e) => println!("{camera}: {e:?}"),
            }
        });
    }

    /// The objects of a folder on the phone, with handle, name and size.
    /// No Cancel during the copies of these tests.
    static NEVER: AtomicBool = AtomicBool::new(false);

    async fn objects(phone: &Phone, dir: &str) -> Vec<(ObjectHandle, String, u64)> {
        let (storage, h) = phone.locate(dir).await.unwrap();
        storage.list_objects(h).await.unwrap().into_iter().map(|o| (o.handle, o.filename, o.size)).collect()
    }

    /// Ctrl+C and Ctrl+V of a file on a real phone, into its own folder and into a subfolder: the
    /// original keeps its name, handle and content, each copy has the same content, the hidden
    /// folder of `copy_inside` is gone; "Keep both" into a folder that has another file with the
    /// name leaves that file untouched. Works in a new folder `EyeCanSee-copia/` of the first storage,
    /// deleted at the end:
    /// `EYECANSEE_MTP=<serial> cargo test --release mtp_copy_inside_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_copy_inside_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            let dir = format!("{}EyeCanSee-copia/", root.dirs[0]);
            assert!(!phone.taken(&dir).await.unwrap(), "{dir} already exists");
            phone.create_dir(&dir).await.unwrap();
            phone.create_dir(&format!("{dir}sub/")).await.unwrap();
            let src = format!("{dir}a.jpg");
            let data: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
            phone.upload(&src, data.len() as u64, None, futures_util::stream::iter([Ok(Bytes::from(data.clone()))])).await.unwrap();
            let before = objects(&phone, &dir).await;
            println!("before: {before:?}");
            let t = std::time::Instant::now();
            let same = phone.copy_inside(&src, &format!("{dir}a (2).jpg"), &NEVER).await;
            println!("same folder: {same:?} in {:?}", t.elapsed());
            let other = phone.copy_inside(&src, &format!("{dir}sub/a.jpg"), &NEVER).await;
            println!("subfolder: {other:?}");
            // "Keep both" into a folder that has another, longer a.jpg: it must stay as it was.
            phone.create_dir(&format!("{dir}keep/")).await.unwrap();
            let longer: Vec<u8> = (0..300_000u32).map(|i| (i * 13 % 241) as u8).collect();
            phone.upload(&format!("{dir}keep/a.jpg"), longer.len() as u64, None, futures_util::stream::iter([Ok(Bytes::from(longer.clone()))])).await.unwrap();
            let both = phone.copy_inside(&src, &format!("{dir}keep/a (2).jpg"), &NEVER).await;
            println!("keep both: {both:?}");
            let kept = objects(&phone, &format!("{dir}keep/")).await;
            println!("keep: {kept:?}");
            let after = objects(&phone, &dir).await;
            let below = objects(&phone, &format!("{dir}sub/")).await;
            println!("after: {after:?}\nsub: {below:?}");
            let (storage, _) = phone.locate(&dir).await.unwrap();
            let content = |h| storage.download_to_vec(h);
            let original = before.iter().find(|o| o.1 == "a.jpg").unwrap();
            let check = async {
                assert!(same.is_ok() && other.is_ok());
                assert!(after.contains(original), "the original keeps name, handle and size");
                assert_eq!(content(original.0).await.unwrap(), data);
                let copy = after.iter().find(|o| o.1 == "a (2).jpg").expect("copy in the same folder");
                assert_eq!(content(copy.0).await.unwrap(), data);
                assert!(!after.iter().any(|o| o.1 == COPY_DIR), "hidden folder left behind");
                let sub = below.iter().find(|o| o.1 == "a.jpg").expect("copy in the subfolder");
                assert_eq!(content(sub.0).await.unwrap(), data);
                assert!(both.is_ok());
                let there = kept.iter().find(|o| o.1 == "a.jpg").expect("the file already there");
                assert_eq!(content(there.0).await.unwrap(), longer, "the file already there untouched");
                let copy = kept.iter().find(|o| o.1 == "a (2).jpg").expect("the copy next to it");
                assert_eq!(content(copy.0).await.unwrap(), data);
                assert!(!kept.iter().any(|o| o.1 == COPY_DIR), "hidden folder left behind");
            };
            let r = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(check)).await;
            phone.delete(&dir).await.unwrap();
            if let Err(e) = r {
                std::panic::resume_unwind(e);
            }
        });
    }

    /// #354, Cancel while a real phone copies by itself: the phone ends the file, then the copy is
    /// gone, wherever it was made. Three copies with Cancel already asked: into another folder (a
    /// free name), into the file's own folder (the hidden folder), over a longer file with the same
    /// name (which must stay as it was). Each ends as cancelled; the original keeps name, handle and
    /// content, and no hidden folder is left. Works in a new folder `EyeCanSee-annulla/` of the
    /// first storage, deleted at the end:
    /// `EYECANSEE_MTP=<serial> cargo test --release mtp_copy_cancel_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_copy_cancel_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            let dir = format!("{}EyeCanSee-annulla/", root.dirs[0]);
            assert!(!phone.taken(&dir).await.unwrap(), "{dir} already exists");
            phone.create_dir(&dir).await.unwrap();
            phone.create_dir(&format!("{dir}sub/")).await.unwrap();
            phone.create_dir(&format!("{dir}keep/")).await.unwrap();
            let src = format!("{dir}a.jpg");
            let data: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
            phone.upload(&src, data.len() as u64, None, futures_util::stream::iter([Ok(Bytes::from(data.clone()))])).await.unwrap();
            let longer: Vec<u8> = (0..300_000u32).map(|i| (i * 13 % 241) as u8).collect();
            phone.upload(&format!("{dir}keep/a.jpg"), longer.len() as u64, None, futures_util::stream::iter([Ok(Bytes::from(longer.clone()))])).await.unwrap();
            let before = (objects(&phone, &dir).await, objects(&phone, &format!("{dir}keep/")).await);
            let asked = AtomicBool::new(true);
            let other = phone.copy_inside(&src, &format!("{dir}sub/a.jpg"), &asked).await;
            let same = phone.copy_inside(&src, &format!("{dir}a (2).jpg"), &asked).await;
            let over = phone.copy_inside(&src, &format!("{dir}keep/a.jpg"), &asked).await;
            println!("other folder: {other:?}\nsame folder: {same:?}\nover a file: {over:?}");
            let after = (objects(&phone, &dir).await, objects(&phone, &format!("{dir}keep/")).await);
            let below = objects(&phone, &format!("{dir}sub/")).await;
            println!("before: {before:?}\nafter: {after:?}\nsub: {below:?}");
            let (storage, _) = phone.locate(&dir).await.unwrap();
            let check = async {
                for r in [&other, &same, &over] {
                    assert_eq!(r.as_ref().unwrap_err().0, "error-cancelled");
                }
                assert_eq!(after, before, "the original and the file that was to be replaced as they were, nothing more");
                assert!(below.is_empty(), "a copy left in the other folder: {below:?}");
                let original = after.0.iter().find(|o| o.1 == "a.jpg").unwrap();
                assert_eq!(storage.download_to_vec(original.0).await.unwrap(), data);
                let there = after.1.iter().find(|o| o.1 == "a.jpg").unwrap();
                assert_eq!(storage.download_to_vec(there.0).await.unwrap(), longer);
            };
            let r = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(check)).await;
            phone.delete(&dir).await.unwrap();
            if let Err(e) = r {
                std::panic::resume_unwind(e);
            }
        });
    }

    /// Audit 2.7, copy and move between the two storages of a real phone (one with a memory card):
    /// a copy into a folder of the second storage and a move to the top of it end up there, with
    /// their content, and nothing is left on the first storage. Works in new folders
    /// `EyeCanSee-two/` of both storages, deleted at the end (with the moved file):
    /// `EYECANSEE_MTP=<serial> cargo test --release mtp_two_storages_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_two_storages_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            assert!(root.dirs.len() >= 2, "the phone has one storage: {:?}", root.dirs);
            let (first, second) = (root.dirs[0].clone(), root.dirs[1].clone());
            let (a, b) = (format!("{first}EyeCanSee-two/"), format!("{second}EyeCanSee-two/"));
            let moved = format!("{second}EyeCanSee-two-moved.jpg");
            for d in [&a, &b, &moved, &format!("{first}EyeCanSee-two-moved.jpg")] {
                assert!(!phone.taken(d).await.unwrap(), "{d} already exists");
            }
            phone.create_dir(&a).await.unwrap();
            phone.create_dir(&b).await.unwrap();
            let data: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
            for name in ["copied.jpg", "moved.jpg"] {
                let up = futures_util::stream::iter([Ok(Bytes::from(data.clone()))]);
                phone.upload(&format!("{a}{name}"), data.len() as u64, None, up).await.unwrap();
            }
            let copy = phone.copy_inside(&format!("{a}copied.jpg"), &format!("{b}copied.jpg"), &NEVER).await;
            let mv = phone.move_into(&format!("{a}moved.jpg"), &second, "EyeCanSee-two-moved.jpg").await;
            // A folder is refused at once, left where it is: the caller copies it file by file.
            phone.create_dir(&format!("{a}folder/")).await.unwrap();
            let t = std::time::Instant::now();
            let folder = phone.move_into(&format!("{a}folder/"), &b, "folder").await;
            let folder_time = t.elapsed();
            println!("copy: {copy:?}, move: {mv:?}, folder: {folder:?} in {folder_time:?}");
            let in_a = objects(&phone, &a).await;
            let in_b = objects(&phone, &b).await;
            let top_first = objects(&phone, &first).await;
            let top_second = objects(&phone, &second).await;
            println!("first storage, folder: {in_a:?}\nsecond storage, folder: {in_b:?}");
            let (storage_b, _) = phone.locate(&b).await.unwrap();
            let check = async {
                assert!(copy.is_ok() && mv.is_ok(), "copy {copy:?}, move {mv:?}");
                let c = in_b.iter().find(|o| o.1 == "copied.jpg").expect("the copy in the folder of the second storage");
                assert_eq!(storage_b.download_to_vec(c.0).await.unwrap(), data);
                let m = top_second.iter().find(|o| o.1 == "EyeCanSee-two-moved.jpg").expect("the moved file at the top of the second storage");
                assert_eq!(storage_b.download_to_vec(m.0).await.unwrap(), data);
                assert!(!top_first.iter().any(|o| o.1.starts_with("EyeCanSee-two-moved")), "the moved file went to the first storage");
                assert!(in_a.iter().any(|o| o.1 == "copied.jpg") && !in_a.iter().any(|o| o.1 == "moved.jpg"), "first storage, folder: {in_a:?}");
                assert!(folder.is_err() && folder_time.as_secs() < 2, "a folder to the other storage: {folder:?} in {folder_time:?}");
                assert!(in_a.iter().any(|o| o.1 == "folder") && !in_b.iter().any(|o| o.1 == "folder"), "the folder stays where it was");
            };
            let r = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(check)).await;
            // Wherever they ended up: the folders, and the moved file read from the storages
            // themselves (the cache of paths may hold an old listing of their tops).
            phone.delete(&a).await.unwrap();
            phone.delete(&b).await.unwrap();
            for top in [&first, &second] {
                let (storage, _) = phone.locate(top).await.unwrap();
                for (h, name, _) in objects(&phone, top).await {
                    if name.starts_with("EyeCanSee-two-moved") {
                        storage.delete(h).await.unwrap();
                    }
                }
            }
            if let Err(e) = r {
                std::panic::resume_unwind(e);
            }
        });
    }

    /// Issue #91, Ctrl+C and Ctrl+V with Replace on a real phone: over a file of its own folder,
    /// over one in a subfolder and over itself, the replaced file gets the copy's content and no
    /// hidden name or folder is left; a copy that fails (its source gone) leaves the file it would
    /// have replaced as it was. "Keep both" in its own folder too, through the hidden folder. Works in a new folder `Download/EyeCanSee-replace/` of the first
    /// storage, deleted at the end:
    /// `EYECANSEE_MTP=<serial> cargo test --release mtp_copy_replace_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn mtp_copy_replace_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let phone = Phone::new(&serial);
            let root = phone.list("").await.unwrap();
            let dir = format!("{}Download/EyeCanSee-replace/", root.dirs[0]);
            assert!(!phone.taken(&dir).await.unwrap(), "{dir} already exists");
            phone.create_dir(&dir).await.unwrap();
            phone.create_dir(&format!("{dir}sub/")).await.unwrap();
            let file = |seed: u32, len: u32| (0..len).map(|i| (i * seed % 251) as u8).collect::<Vec<u8>>();
            let (a, b, c) = (file(7, 100_000), file(13, 300_000), file(17, 50_000));
            for (name, data) in [("a.jpg", &a), ("b.jpg", &b), ("sub/a.jpg", &c)] {
                phone.upload(&format!("{dir}{name}"), data.len() as u64, None, futures_util::stream::iter([Ok(Bytes::from(data.clone()))])).await.unwrap();
            }
            let src = format!("{dir}a.jpg");
            // Not a replace: "Keep both" in its own folder, through the hidden folder.
            let both = phone.copy_inside(&src, &format!("{dir}a (2).jpg"), &NEVER).await;
            println!("keep both: {both:?}");
            let same = phone.copy_inside(&src, &format!("{dir}b.jpg"), &NEVER).await;
            println!("over b.jpg: {same:?}");
            let below = phone.copy_inside(&src, &format!("{dir}sub/a.jpg"), &NEVER).await;
            println!("over sub/a.jpg: {below:?}");
            let itself = phone.copy_inside(&src, &src, &NEVER).await;
            println!("over itself: {itself:?}");
            let failed = phone.copy_inside(&format!("{dir}missing.jpg"), &format!("{dir}b.jpg"), &NEVER).await;
            println!("from a missing file: {failed:?}");
            let after = objects(&phone, &dir).await;
            let sub = objects(&phone, &format!("{dir}sub/")).await;
            println!("after: {after:?}\nsub: {sub:?}");
            let (storage, _) = phone.locate(&dir).await.unwrap();
            let content = |list: &[(ObjectHandle, String, u64)], name: &str| {
                let h = list.iter().find(|o| o.1 == name).unwrap_or_else(|| panic!("{name} missing")).0;
                storage.download_to_vec(h)
            };
            let check = async {
                assert!(both.is_ok() && same.is_ok() && below.is_ok() && itself.is_ok(), "copies failed");
                assert!(failed.is_err(), "a copy from a missing file");
                let mut names: Vec<&str> = after.iter().map(|o| o.1.as_str()).collect();
                names.sort();
                assert_eq!(names, ["a (2).jpg", "a.jpg", "b.jpg", "sub"], "one file per name, nothing hidden left");
                assert_eq!(sub.iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["a.jpg"]);
                assert_eq!(content(&after, "a.jpg").await.unwrap(), a);
                assert_eq!(content(&after, "a (2).jpg").await.unwrap(), a);
                assert_eq!(content(&after, "b.jpg").await.unwrap(), a, "b.jpg replaced, and kept by the failed copy");
                assert_eq!(content(&sub, "a.jpg").await.unwrap(), a);
            };
            let r = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(check)).await;
            phone.delete(&dir).await.unwrap();
            if let Err(e) = r {
                std::panic::resume_unwind(e);
            }
        });
    }

    /// MS (audit 28/11, R8): a RAW photo with its sidecar into EyeCanSee's trash of a phone,
    /// "A.CR2" there already. On a phone an item goes into the trash under a free name first,
    /// then takes the name chosen for the pair: the trash read for that second name held the photo
    /// itself, which got one number more than its sidecar ("a (2) (2).CR2" with "a (2).CR2.xmp"),
    /// and Restore did not find them together. On mtp-rs's virtual phone, made of folders of this
    /// computer.
    #[test]
    fn ms_a_raw_and_its_sidecar_into_a_phones_trash_keep_one_name() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::source::{Deletion, Store, TRASH_DIR};
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-ms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, text) in [("X/a.CR2", "photo"), ("X/a.CR2.xmp", "sidecar"), (&format!("X/{TRASH_DIR}/A.CR2") as &str, "older")] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), text).unwrap();
        }
        let serial = format!("eyecansee-test-ms-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(std::sync::Arc::new(super::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(crate::sidecar_follow::delete(&op, "Internal storage/X/a.CR2", Deletion::TrashFolder, &mut Default::default()));
        drop(op);
        drop(rt);
        unregister_virtual_device(device.location_id);
        let read = |d: &std::path::Path| {
            let mut names: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        let (left, trash) = (read(&root.join("X")), read(&root.join("X").join(TRASH_DIR)));
        let content = std::fs::read_to_string(root.join("X").join(TRASH_DIR).join("a (2).CR2")).ok();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(r, Ok(()));
        assert_eq!(left, [TRASH_DIR], "photo and sidecar gone from the folder");
        assert_eq!(trash, ["A.CR2", "a (2).CR2", "a (2).CR2.xmp"], "the photo and its sidecar with the same number");
        assert_eq!(content.as_deref(), Some("photo"));
    }

    /// Audit 30/12 T30c.2: folders one inside another past `MAX_DEPTH`, on a phone too: said, not gone
    /// down for ever, on a device that could tell of folders without an end. On mtp-rs's virtual phone.
    #[test]
    fn folders_too_deep_are_not_gone_down() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-deep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("X").join("a/".repeat(crate::source::MAX_DEPTH + 2))).unwrap();
        // A made-up serial.
        let serial = format!("eyecansee-test-deep-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let phone = super::Phone::new(&serial);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let p = crate::transfer::Progress::default();
        let walked = |dir: String| rt.block_on(phone.walk(&dir, &p)).map(|f| f.len()).map_err(|e| e.0);
        let (whole, below) = (walked("Internal storage/X/".into()), walked("Internal storage/X/a/a/".into()));
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((whole, below), (Err("error-too-deep"), Ok(crate::source::MAX_DEPTH)));
    }

    /// DC4 (audit 27/11): a phone deletes a folder whole (`DeleteObject` is recursive), so a
    /// folder emptied by a move goes only once a listing just before finds it empty. On mtp-rs's
    /// virtual phone, made of folders of this computer: `X/` moved to this computer, with a photo
    /// that arrives in it once the move has looked through it (written on the phone's side, as the
    /// camera would), and in another folder a file the listing cannot describe (mtp-rs leaves it
    /// out of the listing). Both stay on the phone, and so does their folder. The last gap, between
    /// that listing and `DeleteObject`: `d18_a_photo_arriving_while_an_emptied_phone_folder_goes_stays`.
    #[test]
    fn dc4_a_folder_moved_off_a_phone_keeps_what_it_did_not_copy() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-dc4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (phone_dir, pc_dir) = (root.join("phone"), root.join("pc"));
        std::fs::create_dir_all(&pc_dir).unwrap();
        // The first of three chunks: its copy waits half way until the late photo is there (`HALF_WAY`).
        for (file, len) in [("X/a.jpg", 3 << 20), ("X/b.jpg", 1), ("Y/c.jpg", 1), ("Y/hidden.jpg", 1)] {
            std::fs::create_dir_all(phone_dir.join(file).parent().unwrap()).unwrap();
            std::fs::write(phone_dir.join(file), vec![7u8; len]).unwrap();
        }
        let serial = format!("eyecansee-test-dc4-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: phone_dir.clone(), read_only: false };
        let config = VirtualDeviceConfig {
            serial: serial.clone(),
            storages: vec![storage],
            watch_backing_dirs: false,
            event_poll_interval: std::time::Duration::from_millis(50),
            undescribable_objects: vec!["Y/hidden.jpg".into()],
            ..Default::default()
        };
        let device = register_virtual_device(&config);
        let phone = Store::Mtp(std::sync::Arc::new(super::Phone::new(&serial)));
        let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(pc_dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let moved = async |folder: &str, p: &Progress| {
            let clip = Clip { op: phone.clone(), base: format!("mtp://{serial}/"), paths: vec![format!("Internal storage/{folder}/")], cut: true, text: String::new() };
            run(&clip, &pc, "/", "", &std::collections::HashMap::new(), p).await.1
        };
        let late = phone_dir.join("X/late.jpg");
        let p = Progress::default();
        let x = rt.block_on(async {
            let go = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
            let arriving = crate::transfer::tests::arrived_meanwhile(&p, &late, &go);
            tokio::join!(crate::source::HALF_WAY.scope(go.clone(), moved("X", &p)), arriving).0
        });
        let y = rt.block_on(moved("Y", &Progress::default()));
        drop(phone);
        drop(rt);
        unregister_virtual_device(device.location_id);
        let there = |f: &str| phone_dir.join(f).exists();
        let found = [there("X/late.jpg"), there("X/a.jpg"), there("X/b.jpg"), there("Y/hidden.jpg"), pc_dir.join("X/a.jpg").exists(), pc_dir.join("Y/c.jpg").exists()];
        let left = p.left.lock().unwrap().clone();
        std::fs::remove_dir_all(&root).unwrap();
        println!("X: {x:?}, left {left:?}; Y: {y:?}");
        assert_eq!(found, [true, false, false, true, true, true], "late.jpg and hidden.jpg on the phone, a.jpg and b.jpg moved, a.jpg and c.jpg copied");
        assert_eq!(left, ["Internal storage/X/late.jpg"], "named at the end");
    }

    /// 16/12, FTL (seen on FTP): a link to a folder on mtp-rs's virtual phone (its storage is a
    /// folder of this computer, `X/link` → `T/`): what the phone shows, and whether deleting it for
    /// good (`Z/link`, another), moving `X/` to the computer or looking for Duplicates touches `T/precious.jpg`. Only
    /// what the virtual phone does (a real phone may show no link at all): printed, for the report.
    #[cfg(unix)]
    #[test]
    #[ignore = "16/12 FTL: what mtp-rs's virtual phone does with a link to a folder, for the report"]
    fn ftl_link_to_a_folder_on_the_virtual_phone() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::source::{Deletion, Store};
        use crate::transfer::{Clip, Progress, run};
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-ftl-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (phone_dir, pc_dir) = (root.join("phone"), root.join("pc"));
        let make = || {
            let _ = std::fs::remove_dir_all(&phone_dir);
            std::fs::create_dir_all(phone_dir.join("T")).unwrap();
            std::fs::create_dir_all(phone_dir.join("X")).unwrap();
            std::fs::write(phone_dir.join("T/precious.jpg"), b"not a jpeg").unwrap();
            std::fs::write(phone_dir.join("X/a.jpg"), b"not a jpeg either").unwrap();
            std::os::unix::fs::symlink("../T", phone_dir.join("X/link")).unwrap();
            std::fs::create_dir_all(phone_dir.join("Z")).unwrap();
            std::os::unix::fs::symlink("../T", phone_dir.join("Z/link")).unwrap();
        };
        make();
        std::fs::create_dir_all(&pc_dir).unwrap();
        let serial = format!("eyecansee-test-ftl-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: phone_dir.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let phone = Store::Mtp(std::sync::Arc::new(super::Phone::new(&serial)));
        let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(pc_dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let kept = || phone_dir.join("T/precious.jpg").exists();
        let listed = rt.block_on(phone.list("Internal storage/X/")).map(|l| (l.dirs, l.files.into_iter().map(|f| f.path).collect::<Vec<_>>()));
        println!("X/ as the phone lists it: {listed:?}");
        let groups = rt.block_on(crate::duplicates::find(&phone, "Internal storage/", true, &Default::default())).map(|g| g.into_iter().map(|g| g.files.into_iter().map(|f| f.path).collect::<Vec<_>>()).collect::<Vec<_>>());
        println!("Duplicates of the storage: {groups:?}");
        let r = rt.block_on(phone.delete("Internal storage/Z/link/", Deletion::Permanent));
        println!("link deleted for good: {r:?}; T/precious.jpg kept: {}", kept());
        let clip = Clip { op: phone.clone(), base: format!("mtp://{serial}/"), paths: vec!["Internal storage/X/".into()], cut: true, text: String::new() };
        let moved = rt.block_on(run(&clip, &pc, "/", "", &std::collections::HashMap::new(), &Progress::default())).1;
        println!("X/ moved to the computer: {moved:?}; T/precious.jpg kept: {}", kept());
        drop(phone);
        drop(rt);
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Audit 6/12, F.2: a phone deletes a folder whole, so an emptied trash is looked into and
    /// then deleted; a photo deleted in between went with it. The move into the trash now waits
    /// for the removal, then finds the trash gone and makes it again. On mtp-rs's virtual phone.
    #[test]
    fn f2_a_photo_deleted_while_a_phones_empty_trash_goes_stays() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::source::{Deletion, Store, TRASH_DIR};
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-f2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("X").join(TRASH_DIR)).unwrap();
        std::fs::write(root.join("X/b.jpg"), b"deleted meanwhile").unwrap();
        let serial = format!("eyecansee-test-f2-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(std::sync::Arc::new(super::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let trash = format!("Internal storage/X/{TRASH_DIR}/");
        assert!(rt.block_on(op.names(&trash)).unwrap().is_empty(), "the phone open, its trash empty");
        // Between the check and the deletion, b.jpg deleted from another thread, until it waits for
        // the lock or, without it, ends in the trash about to go.
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let other = op.clone();
        crate::source::REMOVING.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                let waiting = || crate::source::TRASH_WAITS.load(std::sync::atomic::Ordering::SeqCst);
                let before = waiting();
                let deleting = std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                    let _ = done_tx.send(rt.block_on(other.delete("Internal storage/X/b.jpg", Deletion::TrashFolder)));
                });
                crate::test_wait::Wait::within(60).until("b.jpg waiting for the lock", || waiting() > before || deleting.is_finished());
            }))
        });
        let removed = rt.block_on(op.remove_empty_dir(&trash));
        let deleted = done_rx.recv_timeout(crate::test_wait::limit(60));
        drop(op);
        drop(rt);
        unregister_virtual_device(device.location_id);
        let kept = std::fs::read(root.join("X").join(TRASH_DIR).join("b.jpg")).ok();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(removed.is_ok(), "the empty trash went: {removed:?}");
        assert!(matches!(deleted, Ok(Ok(()))), "b.jpg deleted: {deleted:?}");
        assert_eq!(kept.as_deref(), Some(&b"deleted meanwhile"[..]), "b.jpg in the trash, not gone with it");
    }

    /// A phone made of the folders under `root` (mtp-rs's virtual phone), its serial and the
    /// `Store` that opens it; `unregister_virtual_device` with the first once done.
    pub(super) fn virtual_phone(root: &std::path::Path, what: &str) -> (u64, crate::source::Store) {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
        let serial = format!("eyecansee-test-{what}-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.to_path_buf(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        (device.location_id, crate::source::Store::Mtp(std::sync::Arc::new(super::Phone::new(&serial))))
    }

    /// The names in a folder of this computer, sorted.
    fn names_in(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// 16/12, D18: a phone deletes a folder whole (`DeleteObject` is recursive), so a folder
    /// emptied by a move was looked into and then deleted; a photo that arrived in between (the
    /// camera, another app) went with it. On mtp-rs's virtual phone, made of folders of this
    /// computer: the photo arrives in `X/` once the removal has started; it stays, in `X/`, and
    /// so does `X/`. The empty `Y/` goes, and nothing hidden is left beside them.
    #[test]
    fn d18_a_photo_arriving_while_an_emptied_phone_folder_goes_stays() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-d18-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["X", "Y"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let (device, op) = virtual_phone(&root, "d18");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(rt.block_on(op.names("Internal storage/X/")).unwrap().is_empty(), "the phone open, X empty");
        // Written on the phone's side by its path, as the camera would.
        let late = root.join("X/late.jpg");
        crate::source::REMOVING.with(|h| *h.borrow_mut() = Some(Box::new(move || std::fs::write(late, b"taken meanwhile").unwrap())));
        let x = rt.block_on(op.remove_empty_dir("Internal storage/X/"));
        let y = rt.block_on(op.remove_empty_dir("Internal storage/Y/"));
        drop(op);
        drop(rt);
        mtp_rs::virtual_device::unregister_virtual_device(device);
        let kept = std::fs::read(root.join("X/late.jpg")).ok();
        let left = names_in(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(kept.as_deref(), Some(&b"taken meanwhile"[..]), "the late photo still in X");
        assert!(x.is_err(), "X not empty, it stays: {x:?}");
        assert_eq!(y, Ok(()), "the empty Y goes");
        assert_eq!(left, ["X"], "X back at its name, Y gone, nothing hidden");
    }

    /// 16/12, D18: a folder set aside to be removed (`.EyeCanSee-removing-<name>`) and left there
    /// (the phone unplugged, EyeCanSee closed) is put right at the next listing of its parent:
    /// gone if empty, back at its name with what it holds otherwise, at "<name> (2)" when its
    /// name was taken meanwhile. On mtp-rs's virtual phone.
    #[test]
    fn d18_a_folder_left_aside_is_put_right_at_the_next_listing() {
        let _one = super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-d18b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, text) in [(".EyeCanSee-removing-X/late.jpg", "x"), (".EyeCanSee-removing-W/w.jpg", "w aside"), ("W/w.jpg", "w new")] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), text).unwrap();
        }
        std::fs::create_dir_all(root.join(".EyeCanSee-removing-Z")).unwrap();
        let (device, op) = virtual_phone(&root, "d18b");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let listed = rt.block_on(op.list("Internal storage/"));
        drop(op);
        drop(rt);
        mtp_rs::virtual_device::unregister_virtual_device(device);
        let left = names_in(&root);
        let read = |f: &str| std::fs::read_to_string(root.join(f)).ok();
        let texts = [read("X/late.jpg"), read("W/w.jpg"), read("W (2)/w.jpg")];
        std::fs::remove_dir_all(&root).unwrap();
        let mut dirs = listed.unwrap().dirs;
        dirs.sort();
        assert_eq!(left, ["W", "W (2)", "X"], "Z gone, X and W back, nothing hidden");
        assert_eq!(texts.each_ref().map(Option::as_deref), [Some("x"), Some("w new"), Some("w aside")]);
        assert_eq!(dirs, ["Internal storage/W (2)/", "Internal storage/W/", "Internal storage/X/"], "the listing shows them as they are now");
    }

    /// TD6: DCIM once took 40 s to list and the log told nothing of it. Every listing of a phone
    /// leaves one line: the folder, how many items, the seconds, those spent finding the folder
    /// apart; no name of a file. In a process of its own: the log is chosen once for each.
    #[test]
    fn td6_a_listing_tells_its_time_in_the_log() {
        let log = std::env::temp_dir().join("eyecansee-td6.log");
        let log = std::env::var_os("EYECANSEE_LOG").map_or(log.with_extension(format!("{}.log", std::process::id())), Into::into);
        if crate::audit_family_1::own_folder_with("mtp::tests::td6_a_listing_tells_its_time_in_the_log", &[("EYECANSEE_LOG", log.as_os_str())]) {
            let _ = std::fs::remove_file(&log);
            return;
        }
        let root = std::env::temp_dir().join(format!("eyecansee-td6-{}", std::process::id()));
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        for name in ["made-up-1.jpg", "made-up-2.jpg"] {
            std::fs::write(root.join("DCIM").join(name), "made up for the tests").unwrap();
        }
        let (location, op) = virtual_phone(&root, "td6");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let listed = rt.block_on(op.list("Internal storage/DCIM/"));
        drop((op, rt));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(listed.unwrap().files.len(), 2);
        let text = std::fs::read_to_string(&log).unwrap();
        let line = text.lines().find(|l| l.contains(": list Internal storage/DCIM/: ")).unwrap_or_else(|| panic!("no line for the listing:\n{text}"));
        assert!(line.contains(": 2 items in ") && line.contains(" s (folder found in "), "{line}");
        assert!(!text.contains("made-up"), "a file's name in the log:\n{text}");
    }
}
