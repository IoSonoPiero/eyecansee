//! Files read from a phone in windows (`Phone::download`): the phone stays free for listings
//! between one window and the next.

use bytes::Bytes;
use mtp_rs::mtp::{DownloadPacing, FileDownload, ObjectHandle};

use super::{Phone, Waiting, error};
use crate::source::{Error, NOT_FOUND};

/// A file read in windows, holding the phone's `downloads` turn until it is dropped.
pub struct Download<'a> {
    file: FileDownload,
    path: String,
    handle: ObjectHandle,
    /// The phone's `turn`, kept while a window is in flight (`holds_session`): mtp-rs holds the
    /// phone until the window is read, so a call taking the turn then waited for the phone while
    /// the window waited for the turn (copy and listing both stuck, mtp-rs 0.38, Windows 2026-11-07).
    window: Option<tokio::sync::MutexGuard<'a, ()>>,
    _turn: tokio::sync::MutexGuard<'a, ()>,
}

impl Download<'_> {
    /// The size the phone gave as the download began.
    pub fn size(&self) -> u64 {
        self.file.size()
    }
}

impl Phone {
    /// A file read in windows of about 0.5 s, sized by mtp-rs from the speed (0.38): the phone stays
    /// free for listings between one and the next. Fixed 4 MB windows (until 0.37) cost ~10% at
    /// 30 MB/s (Galaxy A57, 2026-11-07); mtp-rs's default of 2 s made a listing or a thumbnail
    /// wait up to ~6 s during a copy (POCO X7 Pro, Windows, 2026-11-07).
    pub async fn download(&self, path: &str) -> Result<Download<'_>, Error> {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        let _turn = self.downloads.lock().await;
        let file = self.queued_on("download", path, handle, storage.download_with_pacing(handle, mtp_rs::mtp::ByteRange::Full, DownloadPacing::MaxCancelDelay(std::time::Duration::from_millis(500)))).await.map_err(error)?;
        Ok(Download { file, path: path.to_string(), handle, window: None, _turn })
    }

    /// A `download` given up before its end (Cancel, or the chunks no longer wanted): mtp-rs reads
    /// the rest of the window in flight (at most about 0.5 s) and gives the phone back clean.
    /// Dropped without it mid-window, the phone answered nothing after it, every listing waiting
    /// for ever (Redmi Note 9 Pro, Cancel while a big file was read, 26/11).
    pub async fn stop_download<'a>(&'a self, download: &mut Download<'a>) {
        // The phone's events stopped meanwhile, as for a call mtp-rs gives up (`Quiet`): waited
        // for, they kept mtp-rs from getting the session back.
        let _quiet = self.quiet();
        if download.file.holds_session() && download.window.is_none() {
            download.window = Some(self.turn.lock().await);
        }
        if let Err(e) = download.file.cancel(mtp_rs::mtp::DEFAULT_CANCEL_TIMEOUT).await {
            log!("phone {}: download {:?} stopped: ERROR {e}", self.serial, download.path);
        }
        download.window = None;
    }

    /// The next chunk (up to 64 KB) of a `download`.
    pub async fn next_chunk<'a>(&'a self, download: &mut Download<'a>) -> Option<Result<Bytes, Error>> {
        if download.window.is_none() {
            let turn = self.take_turn().await;
            // Deleted since the last window (`gone`): the next one, if any, is not asked.
            if download.file.bytes_received() < download.file.size() && self.dead(&download.path, download.handle) {
                return Some(Err(error(self.not_asked("next_chunk", &download.path))));
            }
            download.window = Some(turn);
        }
        let mut chunk = {
            let _waiting = Waiting::start(&self.serial, "next_chunk", &download.path);
            download.file.next_chunk().await
        };
        #[cfg(test)]
        if let Some(e) = super::unplugged::refused(&self.serial, "next_chunk", &download.path).or_else(|| super::turn::pulled(&self.serial)) {
            chunk = Some(Err(e));
        }
        if let Some(Err(e)) = &mut chunk {
            self.heard("next_chunk", &download.path, e).await;
        }
        if !download.file.holds_session() {
            download.window = None;
        }
        chunk.map(|r| r.map_err(error))
    }
}
