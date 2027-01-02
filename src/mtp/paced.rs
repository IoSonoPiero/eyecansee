//! A file written to a phone, paced by mtp-rs (`UploadPacing`, mtp-rs #62): `PACING`, its
//! `KeepDates`, sends a file in windows of about 2 s whenever that costs nothing: a file with no
//! date, a phone that keeps the date in windows too (the Redmi Note 9 Pro: mtp-rs 0.43 asks it
//! once a session, before the first dated file of 32 MB or more, with a hidden file of one byte
//! deleted at once) and a phone that has shown it drops dates anyway. Otherwise a file with a
//! date goes in one piece, so a pasted file keeps its original's date (DT). The phone's turn
//! (`Phone::turn`) is held only while a transfer is in flight (`FileUpload::holds_session`), as
//! for a download (`Phone::next_chunk`): between two windows a listing or a thumbnail asked
//! meanwhile goes to the phone, and waits for one window, not for the whole file (MT62). A file
//! in one piece holds the turn from its first chunk to its end; a big one is said in the status
//! bar (`turn::Deaf`), as mtp-rs tells (`FileUpload::is_windowed`). A phone that cannot take
//! windows (Windows, cameras) always gets the file in one piece. In windows a file is written
//! under a hidden name (`part`) until it is whole; a phone that does not rename gets it in one
//! piece under its own name.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};

use futures_util::{Stream, StreamExt};
use mtp_rs::mtp::{FileUpload, NewObjectInfo, ObjectHandle, Storage, UploadPacing};

use super::part::{self, Part};
use super::{Bytes, Error, LONG_COPY, Ordering, Phone, Waiting, cache, error, gone, left, turn, wire_date};
use crate::source;

/// How long a window of an upload lasts at most, about.
pub(super) const WINDOW: std::time::Duration = mtp_rs::DEFAULT_UPLOAD_WINDOW_TIME;

/// How EyeCanSee's uploads are paced: the date first (Piero, 8/12, decision A).
pub(super) const PACING: UploadPacing = UploadPacing::KeepDates(WINDOW);

/// Whether the phone answers nothing until an upload of `size` bytes ends, said in the status bar
/// (`turn::Deaf`): a big file (`LONG_COPY`) in one piece. In windows the phone answers between
/// two of them.
fn deaf_while(size: u64, windowed: bool) -> bool {
    size >= LONG_COPY && !windowed
}

/// How this session's files go to the phone, learned from the first ones (`Phone::send_whole`).
#[derive(Default)]
pub(super) struct Ways {
    /// Files without a date, and with one, go in windows: each is written under a hidden name.
    windows: [AtomicBool; 2],
    /// The phone refused to rename: every file in one piece, under its own name.
    no_rename: AtomicBool,
    /// The files on their way to it: with one, EyeCanSee closing leaves the session as it is
    /// (`let_go.rs`).
    sending: AtomicUsize,
    /// The files being written, each until it has its name, or what it left is gone.
    writing: AtomicUsize,
    /// "Close anyway": the files on their way stop (`stops`), and no other begins.
    stop: AtomicBool,
}

/// Asked by `let_go.rs`, which Windows does not have.
#[cfg(not(windows))]
impl Ways {
    pub(super) fn sending(&self) -> bool {
        self.sending.load(Ordering::Relaxed) > 0
    }

    pub(super) fn writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst) > 0
    }

    pub(super) fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Ways {
    pub(super) fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Whether `upload` stops here: between two windows, or anywhere in a file that goes in one piece.
    fn stops(&self, upload: &FileUpload) -> bool {
        self.stopped() && !(upload.is_windowed() && upload.holds_session())
    }
}

/// One more in a count of `Ways` while it lives, however that ends: `sending`, from before the
/// phone is told of a file until its last byte; `writing`, to the end of `send_whole`.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn start(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The bytes given to mtp-rs at a time: its windows are of whole MiB, so each ends with a piece,
/// also those of a save, which comes in one chunk.
const PIECE: usize = 1 << 20;

/// An upload that failed: what went wrong, and the object it left on the phone.
pub(super) type Failed = (mtp_rs::Error, Option<ObjectHandle>);

impl Phone {
    /// Writes a file of `size` bytes from a stream, replacing one with the same name, deleted
    /// first (MTP has no replace: Android refuses the name, other devices [Unverified]). A partial
    /// file left by an error is deleted. `modified`: the date the phone gives the file (a copy
    /// keeps its original's, DT), which MTP takes only with it, on Windows too (mtp-rs 0.39,
    /// MT41); `None`: today.
    pub async fn upload<S>(&self, path: &str, size: u64, modified: Option<std::time::SystemTime>, data: S) -> Result<(), Error>
    where
        S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let there = self.taken(path).await?;
        left::taken(&self.serial, path);
        if there {
            self.delete(path).await?;
        }
        self.send_new(path, size, modified, data).await
    }

    /// `upload` under a name the caller saw free: an item that has it by now stays, "already
    /// exists" (`still_free`). Looked at once: a second look, that of `upload`, took a file come
    /// in between for the one to replace, and deleted it (TELUPL). What comes after it is never
    /// deleted either: only the object this upload made goes, by its handle (`name_whole`,
    /// `not_uploaded`).
    pub async fn upload_new<S>(&self, path: &str, size: u64, modified: Option<std::time::SystemTime>, data: S) -> Result<(), Error>
    where
        S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        self.still_free(path).await?;
        // In the tests: what happens meanwhile (a file that takes the name).
        #[cfg(test)]
        part::answered(path).await;
        left::taken(&self.serial, path);
        self.send_new(path, size, modified, data).await
    }

    /// The end of both: `path`, a free name, written.
    async fn send_new<S>(&self, path: &str, size: u64, modified: Option<std::time::SystemTime>, data: S) -> Result<(), Error>
    where
        S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let (storage, parent) = self.locate(&source::parent(path)).await?;
        // mtp-rs takes each chunk as the phone takes the one before (back pressure).
        let data = futures_util::StreamExt::inspect(data, |_| Waiting::moved(&self.serial));
        let mut info = NewObjectInfo::file(source::name(path), size);
        info.modified = modified.and_then(wire_date);
        // The date first, in windows when that keeps it, then under a hidden name until whole;
        // the phone's turn held only while a transfer is in flight (`paced`).
        self.send_whole((&storage, parent), info, path, data).await
    }

    /// Writes `data` as the new file `path`, a free name, described by `info` (`Phone::upload`):
    /// in one piece under its own name, in windows under a hidden one (`part`) until it is whole.
    pub(super) async fn send_whole<S>(&self, (storage, parent): (&Storage, Option<ObjectHandle>), info: NewObjectInfo, path: &str, data: S) -> Result<(), Error>
    where
        S: Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let (_writing, sending) = (Counted::start(&self.ways.writing), Counted::start(&self.ways.sending));
        if self.ways.stopped() {
            return Err(error(mtp_rs::Error::Cancelled));
        }
        // Refused with the bytes of the file on their way, Android answers nothing more; an empty
        // file is asked too, for the refusal to tell the name.
        if part::asked_first(path) {
            self.takes_name((storage, parent), path).await?;
        }
        let (size, given, given_up) = (info.size, AtomicU64::new(0), AtomicBool::new(false));
        let data = data.inspect(|piece| match piece {
            Ok(piece) => _ = given.fetch_add(piece.len() as u64, Ordering::Relaxed),
            Err(_) => given_up.store(true, Ordering::Relaxed),
        });
        let (sent, part) = match self.begin((storage, parent), info, path).await {
            Ok((upload, part)) => (self.feed(upload, path, data).await, part),
            Err(e) => (Err(e), None),
        };
        drop(sending);
        let h = match sent {
            Ok(h) => h,
            Err((cause, mut partial)) => {
                // Cancelled with all its bytes there: whole, a listing would give it its name (`tidy_parts`).
                if let Some(part) = &part
                    && given_up.load(Ordering::Relaxed)
                    && given.load(Ordering::Relaxed) >= size
                {
                    partial = self.unwanted(storage, partial, &format!("{}{}", source::parent(path), part.name()), size).await;
                }
                return Err(self.not_uploaded(storage, path, cause, partial).await);
            }
        };
        if let Some(part) = part {
            self.name_whole(storage, h, &part, path).await?;
        }
        self.handles.lock().unwrap().insert(path.to_string(), h);
        Ok(())
    }

    /// The upload of `path` begun, with the hidden name it is written under when it goes in windows.
    /// Whether it does is known only once begun, so it is begun under a hidden name: in windows it
    /// never has its own on the phone before it is whole, not even empty (a listing meanwhile saw
    /// the name taken, and the file, arrived, was thrown away as "already exists"); in one piece
    /// nothing is on the phone yet, and it is begun again under its own. The first one in windows
    /// with, or without, a date (`Ways`) tries that the phone renames a file (`renames`); one that
    /// refuses gets every file in one piece. So does a name the phone may refuse (`asked_first`),
    /// which it has just been asked about (`takes_name`).
    async fn begin(&self, (storage, parent): (&Storage, Option<ObjectHandle>), info: NewObjectInfo, path: &str) -> Result<(FileUpload, Option<Part>), Failed> {
        let own = source::name(path);
        if part::keeps_name(own, info.size) {
            return Ok((self.start_own(storage, parent, info, path, PACING).await?, None));
        }
        let can_rename = self.open.get().is_some_and(|(device, _)| device.capabilities().can_rename);
        if !can_rename || self.ways.no_rename.load(Ordering::Relaxed) || part::asked_first(path) {
            return Ok((self.start_own(storage, parent, info, path, UploadPacing::HeldOpen).await?, None));
        }
        let hidden = async || {
            let (part, mut info) = (Part::of(own, info.size), info.clone());
            info.filename = part.name().to_string();
            let upload = self.queued("upload", path, storage.start_upload(parent, info, PACING)).await.map_err(|e| (e.source, e.partial))?;
            Ok::<_, Failed>((upload, part))
        };
        let (upload, part) = hidden().await?;
        if !upload.is_windowed() {
            drop((upload, part));
            return Ok((self.start_own(storage, parent, info, path, PACING).await?, None));
        }
        let windows = &self.ways.windows[usize::from(info.modified.is_some())];
        if windows.load(Ordering::Relaxed) {
            return Ok((self.started(upload, path), Some(part)));
        }
        let renamed = self.renames(storage, path, upload, &part).await?;
        log!("phone {}: files {} a date go in windows, renamed once whole: {renamed}", self.serial, if info.modified.is_some() { "with" } else { "without" });
        if !renamed {
            self.ways.no_rename.store(true, Ordering::Relaxed);
            return Ok((self.start_own(storage, parent, info, path, UploadPacing::HeldOpen).await?, None));
        }
        windows.store(true, Ordering::Relaxed);
        let (upload, part) = hidden().await?;
        Ok((self.started(upload, path), Some(part)))
    }

    /// The upload of `path` begun under its own name, to go in one piece. One that would go in
    /// windows all the same [never seen: an empty file does not, and the others were just asked]
    /// is not left to: cut short, it would stay under its name looking whole. The object it made,
    /// still empty, goes, and the file is held open.
    async fn start_own(&self, storage: &Storage, parent: Option<ObjectHandle>, info: NewObjectInfo, path: &str, pacing: UploadPacing) -> Result<FileUpload, Failed> {
        let upload = self.start_paced(storage, parent, info.clone(), path, pacing).await?;
        if !upload.is_windowed() {
            return Ok(upload);
        }
        if let Some(h) = self.queued("upload", path, upload.cancel()).await {
            self.queued("delete", path, storage.delete(h)).await.map_err(|e| (e, None))?;
        }
        self.start_paced(storage, parent, info, path, UploadPacing::HeldOpen).await
    }

    /// Whether the phone renames a file: tried on the object of `upload`, begun in windows under
    /// the hidden name `part` and still empty, which takes another hidden name and goes. Both names
    /// count as being written meanwhile: a listing leaves the object alone.
    async fn renames(&self, storage: &Storage, path: &str, upload: FileUpload, part: &Part) -> Result<bool, Failed> {
        // Its other name tells the size of the file too: left there empty, it is a rest, not a whole file.
        let other = Part::new(upload.size());
        let Some(h) = self.queued("upload", path, upload.cancel()).await else { return Ok(false) };
        self.own.mark(h);
        let renamed = self.queued("rename", path, storage.rename(h, other.name())).await;
        let gone = self.queued("delete", path, storage.delete(h)).await;
        // A listing meanwhile saw it under one of the two.
        let dir = source::parent(path);
        for name in [part.name(), other.name()] {
            cache::forget(&mut self.handles.lock().unwrap(), &format!("{dir}{name}"));
        }
        gone.map_err(|e| (e, None))?;
        Ok(renamed.is_ok())
    }

    /// The whole file `h`, written under the hidden name `part`, takes the name of `path`. A name
    /// taken meanwhile is never replaced ("already exists"). Not named, the file goes, never left
    /// hidden: the error says so, naming it, and what it was copied from is still there.
    async fn name_whole(&self, storage: &Storage, h: ObjectHandle, part: &Part, path: &str) -> Result<(), Error> {
        self.own.mark(h);
        let own = source::name(path);
        let named = match self.free_now(path).await {
            Ok(()) => match self.queued("rename", path, storage.rename(h, own)).await {
                Ok(()) => Ok(()),
                Err(e) => Err(self.not_named(storage, h, path, e).await),
            },
            Err(e) => Err(e),
        };
        if let Err(e) = &named {
            let gone = self.queued("delete", path, storage.delete(h)).await;
            log!("phone {}: upload of {path:?} whole, not given its name ({e:?}), deleted: {gone:?}", self.serial);
        }
        // A listing meanwhile saw it under its hidden name.
        cache::forget(&mut self.handles.lock().unwrap(), &format!("{}{}", source::parent(path), part.name()));
        named
    }

    /// Nothing at `path`, the name of a file that has arrived whole (`still_free`). A name the
    /// folder is only remembered to have is asked of the phone again before the file is thrown
    /// away for it: what is remembered may be older than a change of this app (the listing of a
    /// folder, answered before a file of it went and looked at after).
    async fn free_now(&self, path: &str) -> Result<(), Error> {
        let Err(e) = self.still_free(path).await else { return Ok(()) };
        if e.0 != "error-exists" {
            return Err(e);
        }
        let own = source::name(path).to_lowercase();
        match self.names(&source::parent(path)).await?.iter().any(|n| n.to_lowercase() == own) {
            true => Err(e),
            false => {
                log!("phone {}: {path:?} remembered as taken, free on the phone", self.serial);
                Ok(())
            }
        }
    }

    /// The error of the whole file `h` that the phone refused to name `path`, with `e`, naming the
    /// file. Whether it is that name the phone does not take, or the phone that renames no more, is
    /// asked at once with another hidden name: only then do the next files go in one piece. One
    /// name refused left every file after it in one piece, the phone answering nothing meanwhile.
    async fn not_named(&self, storage: &Storage, h: ObjectHandle, path: &str, e: mtp_rs::Error) -> Error {
        let refused = !(gone(&e) || matches!(e, mtp_rs::Error::Timeout | mtp_rs::Error::NoAnswerAfterData | mtp_rs::Error::NoAnswer | mtp_rs::Error::Busy));
        if refused {
            let other = Part::new(0);
            let renames = self.queued("rename", path, storage.rename(h, other.name())).await;
            log!("phone {}: {path:?} not given its name ({e}), another hidden name: {renames:?}", self.serial);
            if renames.as_ref().is_err_and(|e| !gone(e)) {
                self.ways.no_rename.store(true, Ordering::Relaxed);
            }
        }
        let own = source::name(path);
        match self.unexplained(path, error(e)).await {
            ("error-detail", detail) => ("error-detail", format!("{own}: {detail}")),
            e => e,
        }
    }

    /// The rests of writes cut short among `parts`, the hidden files (`part::is_part`) of a folder
    /// of `storage` just listed, each with the object the listing gave, deleted
    /// (`part::left_behind`; `ended`: `part::ended` before the listing was asked). By that object,
    /// and only once the phone says it still has that hidden name and is still smaller than the
    /// whole file: one named since, or whole by now, stays. One left whole, EyeCanSee closed before it
    /// was named, has the name of its file (MTPINT, `part::left_whole`), asked again in the same way;
    /// never in place of another (`put_back`). One that was cancelled is left to `tidy_left`, which deletes
    /// it (`left::is_unwanted`). Whether any was named: the listing is then old.
    pub(super) async fn tidy_parts(&self, storage: &Storage, parts: Vec<(source::File, ObjectHandle)>, ended: u64) -> bool {
        let alone = self.open.get().is_some_and(|(device, _)| device.capabilities().supports_windowed_upload);
        let mut named = false;
        for (file, h) in parts {
            let whole = part::left_whole(&self.serial, &file, (ended, alone), part::now());
            if whole.is_none() && !part::left_behind(&self.serial, &file, (ended, alone), part::now()) {
                continue;
            }
            if whole.is_some() && left::is_unwanted(&self.serial, &file.path) {
                continue;
            }
            let now = self.queued_on("info", &file.path, h, storage.get_object_info(h)).await.map(|o| (o.filename, o.size));
            let same = now.as_ref().ok().filter(|(name, _)| name == source::name(&file.path));
            let done = match (same, whole) {
                (Some((name, size)), Some(own)) if part::whole(name, *size) => self.put_back(&file.path, own).await.map(|()| {
                    named = true;
                    part::named(name);
                    "given its name"
                }),
                (Some((name, size)), None) if part::cut(name, *size) => self.delete_object(storage, &file.path, h).await.map(|()| "deleted"),
                _ => Ok("left alone"),
            };
            log!("phone {}: {:?}, left by a write not ended (the phone says it is {now:?}): {done:?}", self.serial, file.path);
        }
        named
    }

    /// `upload`, begun for `path`, marked as ours and told in the log (`start_paced`).
    fn started(&self, upload: FileUpload, path: &str) -> FileUpload {
        if let Some(h) = upload.handle() {
            self.own.mark(h);
        }
        log!("phone {}: upload of {path}: {} bytes, windowed {}", self.serial, upload.size(), upload.is_windowed());
        upload
    }

    /// Begins to write the new object `info` in the folder `parent` of `storage`, paced by
    /// `pacing` (`PACING` for the app), marked as ours as soon as the phone has made it
    /// (`events::Own`). `path` names the file in the log and in the status bar.
    pub(super) async fn start_paced(&self, storage: &Storage, parent: Option<ObjectHandle>, info: NewObjectInfo, path: &str, pacing: UploadPacing) -> Result<FileUpload, Failed> {
        let upload = self.queued("upload", path, storage.start_upload(parent, info, pacing)).await.map_err(|e| (e.source, e.partial))?;
        Ok(self.started(upload, path))
    }

    /// Hands `data`, the whole file, to the `upload` begun by `start_paced`: its handle.
    pub(super) async fn feed<S>(&self, mut upload: FileUpload, path: &str, mut data: S) -> Result<ObjectHandle, Failed>
    where
        S: Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let _deaf = deaf_while(upload.size(), upload.is_windowed()).then(|| turn::Deaf::start(&self.serial, path));
        let mut window = None;
        // The window in flight: when it opened and the bytes written before it; how many ended.
        let mut opened = (std::time::Instant::now(), 0);
        let mut windows = 0u32;
        while let Some(chunk) = data.next().await {
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(e) => {
                    let cause = if e.kind() == std::io::ErrorKind::Interrupted { mtp_rs::Error::Cancelled } else { mtp_rs::Error::Io { message: e.to_string() } };
                    return Err(self.cut(upload, window, cause).await);
                }
            };
            if window.is_none() {
                window = Some(self.take_turn().await);
                opened = (std::time::Instant::now(), upload.bytes_written());
            }
            let r = {
                let _waiting = Waiting::start(&self.serial, "upload", path);
                self.hand(&mut upload, path, chunk).await
            };
            #[cfg(test)]
            let r = turn::pulled(&self.serial).map_or(r, |e| Err((e, None)));
            match r {
                Ok(true) => {}
                Ok(false) => return Err(self.cut(upload, window, mtp_rs::Error::Cancelled).await),
                Err(mut e) => {
                    self.heard("upload", path, &mut e.0).await;
                    return Err(e);
                }
            }
            if !upload.holds_session() && window.take().is_some() {
                windows += 1;
                log!("phone {}: upload of {path}: window {windows}, {} bytes in {:.2} s", self.serial, upload.bytes_written() - opened.1, opened.0.elapsed().as_secs_f32());
            }
        }
        if window.is_none() {
            window = Some(self.take_turn().await);
        }
        // Fewer bytes than the file has: mtp-rs's `Io` is then of `data`, not of the link.
        let whole = upload.bytes_written() == upload.size();
        let mut r = {
            let _waiting = Waiting::start(&self.serial, "upload", path);
            upload.finish().await.map_err(|e| (e.source, e.partial))
        };
        if let Err(e) = &mut r
            && whole
        {
            self.heard("upload", path, &mut e.0).await;
        }
        drop(window);
        if let Some(h) = r.as_ref().ok().copied().or(r.as_ref().err().and_then(|e| e.1)) {
            self.own.mark(h);
        }
        r
    }

    /// `chunk` given to `upload` a piece at a time: `false` when it stops before the end of it
    /// (`Ways::stops`).
    async fn hand(&self, upload: &mut FileUpload, path: &str, mut chunk: Bytes) -> Result<bool, Failed> {
        loop {
            #[cfg(test)]
            if upload.bytes_written() > 0 && !upload.holds_session() {
                crate::replace::seen::meanwhile::run(&format!("between windows {path}"));
            }
            if self.ways.stops(upload) {
                log!("phone {}: upload of {path}: stopped at {} bytes, EyeCanSee is closing", self.serial, upload.bytes_written());
                return Ok(false);
            }
            // Before the piece goes: the virtual phone makes the file of what it was given.
            #[cfg(test)]
            if let Some(e) = super::unplugged::cut(&self.serial) {
                return Err((e, None));
            }
            let piece = chunk.split_to(chunk.len().min(PIECE));
            upload.write_chunk(piece).await.map_err(|e| (e.source, e.partial))?;
            if chunk.is_empty() {
                return Ok(true);
            }
        }
    }

    /// `upload` cut short for `cause` (a source that failed, EyeCanSee closing), in the turn `window`
    /// or in one of its own: what the phone took stays, named.
    async fn cut(&self, upload: FileUpload, window: Option<turn::Turn<'_>>, cause: mtp_rs::Error) -> Failed {
        let _window = match window {
            Some(w) => w,
            None => self.take_turn().await,
        };
        (cause, upload.cancel().await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

    /// MT42: the status bar says the phone answers nothing (`turn::Deaf`) only while a big file
    /// goes in one piece, as mtp-rs paces it (`PACING`, `KeepDates`). On mtp-rs's virtual phone,
    /// made of folders of this computer, files of `LONG_COPY` written by `Phone::upload`, each
    /// chunk noting whether the bar would say so: on a phone that keeps dates, a file with a date
    /// goes in one piece (said, and the date kept), one without in windows (not said); on a phone
    /// that drops dates (a Galaxy S23 Ultra, mtp-rs #68), the first file with a date goes in one
    /// piece, mtp-rs learns the date was dropped, and the next one goes in windows (not said).
    #[test]
    fn mt42_phone_busy_only_for_an_upload_in_one_piece() {
        let _one = crate::mtp::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // 15/7/2025 10:20:30 UTC, far from now: mtp-rs reads it back to learn whether the phone keeps it.
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_752_574_830);
        let chunk = Bytes::from(vec![7u8; 1 << 20]);
        let size = LONG_COPY;
        // Each file: (name, its date) → whether the bar said "busy" while its chunks went, and its date there.
        let run = |keeps: bool, files: &[(&str, Option<std::time::SystemTime>)]| {
            let root = std::env::temp_dir().join(format!("eyecansee-mt42-{keeps}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("phone")).unwrap();
            let serial = format!("eyecansee-test-mt42-{keeps}-{}", std::process::id());
            let base = format!("mtp://{serial}/");
            let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
            let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, keeps_upload_dates: keeps, ..Default::default() };
            let device = register_virtual_device(&config);
            let phone = Phone::new(&serial);
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let mut said = Vec::new();
            for (name, date) in files {
                let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                let (s, b) = (seen.clone(), base.clone());
                let chunks = (0..size >> 20).map(|_| Ok(chunk.clone()));
                let data = futures_util::stream::iter(chunks).inspect(move |_| s.lock().unwrap().push(turn::deaf(&b).is_some()));
                rt.block_on(phone.upload(&format!("Internal storage/{name}"), size, *date, data)).unwrap();
                let file = root.join("phone").join(name);
                assert_eq!(std::fs::metadata(&file).unwrap().len(), size);
                let modified = std::fs::metadata(&file).unwrap().modified().ok();
                // The first chunk is asked before the upload starts: the rest tell.
                let busy = seen.lock().unwrap()[1..].iter().all(|b| *b);
                let free = seen.lock().unwrap()[1..].iter().all(|b| !*b);
                assert!(busy || free, "{name}: said for part of the file only: {:?}", seen.lock().unwrap());
                said.push((busy, modified));
                assert_eq!(turn::deaf(&base), None, "{name}: not said once written");
            }
            drop((phone, rt));
            unregister_virtual_device(device.location_id);
            std::fs::remove_dir_all(&root).unwrap();
            said
        };
        let keeps = run(true, &[("dated.bin", Some(then)), ("undated.bin", None)]);
        assert_eq!(keeps[0], (true, Some(then)), "with a date, on a phone that keeps it: one piece, said, the date kept");
        assert!(!keeps[1].0, "without a date: windows, not said");
        let drops = run(false, &[("first.bin", Some(then)), ("second.bin", Some(then))]);
        assert!(drops[0].0, "the first with a date: one piece, said");
        assert!(!drops[1].0, "the phone has shown it drops dates: windows, not said");
    }
}
