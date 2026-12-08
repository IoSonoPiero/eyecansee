//! A file written to a phone, paced by mtp-rs 0.42 (`UploadPacing::KeepDates`, mtp-rs #62): a
//! file with a date in one piece to a phone that keeps it, so a pasted file keeps its original's
//! date, in windows of about 2 s otherwise. The phone's turn (`Phone::turn`) is held only while a
//! transfer is in flight, as for a download (`Phone::next_chunk`), so between two windows a listing
//! or a thumbnail asked meanwhile waits for one window, not for the whole file. A phone that
//! cannot take windows (Windows, cameras) gets the file in one piece, holding the turn from its
//! first chunk to its end, as before.

use futures_util::{Stream, StreamExt};
use mtp_rs::mtp::{NewObjectInfo, ObjectHandle, Storage, UploadPacing};

use super::{Bytes, Phone, Waiting};

/// How long a window of an upload lasts at most.
pub(super) const WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

/// An upload that failed: what went wrong, and the object it left on the phone.
pub(super) type Failed = (mtp_rs::Error, Option<ObjectHandle>);

impl Phone {
    /// Writes `data` as the new object `info` in the folder `parent` of `storage`: its handle,
    /// marked as ours as soon as the phone has made it (`events::Own`). `path` names the file in
    /// the log and in the status bar.
    pub(super) async fn send_paced<S>(&self, storage: &Storage, parent: Option<ObjectHandle>, info: NewObjectInfo, path: &str, mut data: S) -> Result<ObjectHandle, Failed>
    where
        S: Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
    {
        let mut upload = self.queued("upload", path, storage.start_upload(parent, info, UploadPacing::KeepDates(WINDOW))).await.map_err(|e| (e.source, e.partial))?;
        if let Some(h) = upload.handle() {
            self.own.mark(h);
        }
        log!("phone {}: upload of {path}: {} bytes, windowed {}", self.serial, upload.size(), upload.is_windowed());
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
