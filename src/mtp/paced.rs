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

use std::sync::atomic::AtomicBool;

use futures_util::{Stream, StreamExt};
use mtp_rs::mtp::{FileUpload, NewObjectInfo, ObjectHandle, Storage, UploadPacing};

use super::part::{self, Part};
use super::{Bytes, Error, LONG_COPY, Ordering, Phone, Waiting, cache, error, turn};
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
}

/// An upload that failed: what went wrong, and the object it left on the phone.
pub(super) type Failed = (mtp_rs::Error, Option<ObjectHandle>);

impl Phone {
    /// Writes `data` as the new file `path`, a free name, described by `info` (`Phone::upload`):
    /// in one piece under its own name, in windows under a hidden one (`part`) until it is whole.
    pub(super) async fn send_whole<S>(&self, (storage, parent): (&Storage, Option<ObjectHandle>), info: NewObjectInfo, path: &str, data: S) -> Result<(), Error>
    where
        S: Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let sent = match self.begin((storage, parent), info, path).await {
            Ok((upload, part)) => self.feed(upload, path, data).await.map(|h| (h, part)),
            Err(e) => Err(e),
        };
        let (h, part) = match sent {
            Ok(sent) => sent,
            Err((cause, partial)) => return Err(self.not_uploaded(storage, path, cause, partial).await),
        };
        if let Some(part) = part {
            self.name_whole(storage, h, &part, path).await?;
        }
        self.handles.lock().unwrap().insert(path.to_string(), h);
        Ok(())
    }

    /// The upload of `path` begun, with the hidden name it is written under when it goes in windows.
    /// Whether it does is known only once begun, and then holds for every file with, or without,
    /// a date (`Ways`): the first one in windows, still empty, tries on the phone that a file can
    /// be renamed, goes, and begins again hidden; or in one piece when the phone refuses.
    async fn begin(&self, (storage, parent): (&Storage, Option<ObjectHandle>), info: NewObjectInfo, path: &str) -> Result<(FileUpload, Option<Part>), Failed> {
        let one_piece = || self.start_paced(storage, parent, info.clone(), path, UploadPacing::HeldOpen);
        let hidden = async || {
            let (part, mut info) = (Part::new(), info.clone());
            info.filename = part.name().to_string();
            Ok((self.start_paced(storage, parent, info, path, PACING).await?, Some(part)))
        };
        let own = source::name(path);
        if part::keeps_name(own, info.size) {
            return Ok((self.start_paced(storage, parent, info, path, PACING).await?, None));
        }
        let can_rename = self.open.get().is_some_and(|(device, _)| device.capabilities().can_rename);
        if !can_rename || self.ways.no_rename.load(Ordering::Relaxed) {
            return Ok((one_piece().await?, None));
        }
        let windows = &self.ways.windows[usize::from(info.modified.is_some())];
        if windows.load(Ordering::Relaxed) {
            return hidden().await;
        }
        let upload = self.start_paced(storage, parent, info.clone(), path, PACING).await?;
        if !upload.is_windowed() {
            return Ok((upload, None));
        }
        let mut renamed = Ok(());
        if let Some(h) = self.queued("upload", path, upload.cancel()).await {
            renamed = self.queued("rename", path, storage.rename(h, Part::new().name())).await;
            self.queued("delete", path, storage.delete(h)).await.map_err(|e| (e, None))?;
        }
        log!("phone {}: files {} a date go in windows, renamed once whole: {renamed:?}", self.serial, if info.modified.is_some() { "with" } else { "without" });
        if renamed.is_err() {
            self.ways.no_rename.store(true, Ordering::Relaxed);
            return Ok((one_piece().await?, None));
        }
        windows.store(true, Ordering::Relaxed);
        hidden().await
    }

    /// The whole file `h`, written under the hidden name `part`, takes the name of `path`. A name
    /// taken meanwhile is never replaced ("already exists"). Not named, the file goes, never left
    /// hidden: the error says so, naming it, and what it was copied from is still there. A phone
    /// that refused gets the next files in one piece under their own names.
    async fn name_whole(&self, storage: &Storage, h: ObjectHandle, part: &Part, path: &str) -> Result<(), Error> {
        self.own.mark(h);
        let own = source::name(path);
        let named = match self.still_free(path).await {
            Ok(()) => self.queued("rename", path, storage.rename(h, own)).await.map_err(|e| {
                self.ways.no_rename.store(true, Ordering::Relaxed);
                match error(e) {
                    ("error-detail", detail) => ("error-detail", format!("{own}: {detail}")),
                    e => e,
                }
            }),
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

    /// The rests of writes cut short among `parts`, the hidden files (`part::is_part`) of a folder
    /// just listed, deleted (`part::left_behind`).
    pub(super) async fn tidy_parts(&self, parts: Vec<source::File>) {
        for file in parts {
            if part::left_behind(&self.serial, &file, std::time::Instant::now()) {
                let gone = self.delete(&file.path).await;
                log!("phone {}: {:?}, the rest of a write cut short, deleted: {gone:?}", self.serial, file.path);
            }
        }
    }

    /// Begins to write the new object `info` in the folder `parent` of `storage`, paced by
    /// `pacing` (`PACING` for the app), marked as ours as soon as the phone has made it
    /// (`events::Own`). `path` names the file in the log and in the status bar.
    pub(super) async fn start_paced(&self, storage: &Storage, parent: Option<ObjectHandle>, info: NewObjectInfo, path: &str, pacing: UploadPacing) -> Result<FileUpload, Failed> {
        let upload = self.queued("upload", path, storage.start_upload(parent, info, pacing)).await.map_err(|e| (e.source, e.partial))?;
        if let Some(h) = upload.handle() {
            self.own.mark(h);
        }
        log!("phone {}: upload of {path}: {} bytes, windowed {}", self.serial, upload.size(), upload.is_windowed());
        Ok(upload)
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
                    // Cut short (Cancel, a source that failed): what the phone took stays, named.
                    let _window = match window.take() {
                        Some(w) => w,
                        None => self.turn.lock().await,
                    };
                    let partial = upload.cancel().await;
                    let cause = if e.kind() == std::io::ErrorKind::Interrupted { mtp_rs::Error::Cancelled } else { mtp_rs::Error::Io { message: e.to_string() } };
                    return Err((cause, partial));
                }
            };
            if window.is_none() {
                window = Some(self.turn.lock().await);
                opened = (std::time::Instant::now(), upload.bytes_written());
            }
            let r = {
                let _waiting = Waiting::start(&self.serial, "upload", path);
                upload.write_chunk(chunk).await
            };
            r.map_err(|e| (e.source, e.partial))?;
            if !upload.holds_session() && window.take().is_some() {
                windows += 1;
                log!("phone {}: upload of {path}: window {windows}, {} bytes in {:.2} s", self.serial, upload.bytes_written() - opened.1, opened.0.elapsed().as_secs_f32());
            }
        }
        if window.is_none() {
            window = Some(self.turn.lock().await);
        }
        let r = {
            let _waiting = Waiting::start(&self.serial, "upload", path);
            upload.finish().await
        };
        drop(window);
        let r = r.map_err(|e| (e.source, e.partial));
        if let Some(h) = r.as_ref().ok().copied().or(r.as_ref().err().and_then(|e| e.1)) {
            self.own.mark(h);
        }
        r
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
