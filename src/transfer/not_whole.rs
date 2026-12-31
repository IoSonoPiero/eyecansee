//! A file written to its end and closed whose copy is not all there (`arrived::NOT_WHOLE`): left out
//! of the paste, which goes on with the others, or stops there (`left_out`).

use std::sync::atomic::Ordering;

use super::Progress;
use crate::source::{Error, Store, parent};

/// So many files in a row that did not arrive whole stop the paste: the server is full, or away
/// though gvfs still answers for its folder, and every file left would be sent for nothing.
const IN_A_ROW: usize = 3;

/// The copy `dest` of `src` that did not arrive whole, `e` (GVFSCO, 25/12: a server that refuses
/// the end of one file under gvfs stopped the whole paste): left out, and the copy goes on, unless
/// the folder of arrival cannot be reached, what arrived of it is still there under its name, or
/// it is one of many (`IN_A_ROW`), which are all named at the end (D346), with how many files were
/// left (`Progress::never_tried`).
pub(super) async fn left_out(src: &str, (to, dest): (&Store, &str), e: Error, p: &Progress) -> Result<(), Error> {
    let row = p.cut_in_a_row.fetch_add(1, Ordering::Relaxed) + 1;
    let away = to.check_dir(&parent(dest)).await;
    if away.is_err() || to.exists(dest).await {
        log!("paste: {src:?} not whole there, the folder of arrival {away:?}: stopping");
        return Err(e);
    }
    log!("paste: {src:?} left out, not whole there, {row} in a row");
    p.failed.lock().unwrap().push((src.to_string(), e.clone()));
    if row < IN_A_ROW {
        return Ok(());
    }
    p.never_tried.store(p.to_come.load(Ordering::Relaxed), Ordering::Relaxed);
    Err(e)
}
