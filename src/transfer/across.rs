//! A file below `through_pc::BIG` moved between the two storages of a phone goes through the memory
//! of this computer, one at a time (SPOSD, 25/12): moved by the phone itself it has the time of the
//! move, and with its original gone the date was lost for ever (Redmi Note 9 Pro, 50 of 50). About
//! three times slower (50 photos of 4 MB to its SD card: 23 s instead of 7). Bigger ones go through a
//! file (`through_pc`), for their bar. A copy stays the phone's: its original keeps the date.

use std::sync::atomic::{AtomicU64, Ordering};

use super::item::{original_date, outcome};
use super::left_out::Fail;
use super::through_pc::{BIG, storage};
use super::{Clip, Progress};
use crate::source::arrived::NOT_WHOLE;
use crate::source::{Deletion, Store, name};

/// Whether the file `src` of a phone, moved to `dest` of the same phone, would lose its date there:
/// another storage, and a date the phone gave (`Progress::dates`). Without one there is nothing to
/// keep, and the phone moves it.
pub(super) fn loses_its_date(src: &str, dest: &str, p: &Progress) -> bool {
    storage(src) != storage(dest) && p.dates.of(src).is_some()
}

/// Whether the paste of `clip` into `to` copies `src` of `size` bytes to `dest` here (`copy`), its
/// original deleted after it.
pub(super) fn here(clip: &Clip, src: &str, (to, dest): (&Store, &str), size: u64, p: &Progress) -> bool {
    let same_phone = matches!((&clip.op, to), (Store::Mtp(a), Store::Mtp(b)) if std::sync::Arc::ptr_eq(a, b));
    clip.cut && same_phone && size < BIG && loses_its_date(src, dest, p)
}

/// `src` of a phone to `dest` of the same phone (`existed`: whether something is there), its `size`
/// bytes read whole before any is written: the phone does one thing at a time. The bytes count once
/// all are there, as when the phone moves a file. Cancel stops the reading; a file being written is
/// finished and moved, as by the phone, and the paste stops before the next one.
pub(super) async fn copy(phone: &Store, src: &str, (dest, existed): (&str, Option<bool>), size: u64, p: &Progress) -> Result<(), Fail> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
    let unused = AtomicU64::new(0);
    let mut data = Vec::with_capacity(size as usize);
    let all = async {
        while let Some(chunk) = rx.recv().await {
            data.extend_from_slice(&chunk.map_err(|e| ("error-detail", e.to_string()))?);
        }
        Ok(())
    };
    let (read, all) = tokio::join!(phone.send_whole(src, size, tx, &unused, &p.cancel), all);
    outcome(read, all, &p.cancel)?;
    let dated = original_date(phone, src, p).await;
    crate::replace::write_dated(phone, dest, size, crate::replace::whole(data), existed, dated).await.map_err(Fail::Stop)?;
    #[cfg(test)]
    crate::source::arrived::late(std::path::Path::new(dest));
    let there = phone.size(dest).await.map_err(Fail::Stop)?;
    if there != size {
        log!("paste: {src:?} not written whole: {there} bytes there of {size}");
        // As in `through_pc`: a new file cut there never stays under its name.
        if existed == Some(false) {
            let gone = phone.delete(dest, Deletion::Permanent).await;
            log!("paste: {dest:?} deleted: {gone:?}");
        }
        return Err(Fail::Stop((NOT_WHOLE, name(src).to_string())));
    }
    p.done.fetch_add(size, Ordering::Relaxed);
    Ok(())
}
