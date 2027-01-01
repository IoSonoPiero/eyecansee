//! The names of the new files of a Convert on a disk of this computer, written to it together, as a
//! paste does (`transfer::synced`): one by one a folder of thousands waited for the disk each time.
//! Not on a USB stick, which may be pulled out: there each is written before the next file.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Files whose names wait at most, and for how long; in the tests only their number counts.
const TOGETHER: usize = 50;
const TOGETHER_FOR: Duration = Duration::from_secs(if cfg!(test) { 3600 } else { 1 });

/// The folders to write, the files given a name in them since the last time, and since when.
#[derive(Default)]
struct Waiting {
    folders: BTreeSet<PathBuf>,
    files: usize,
    since: Option<Instant>,
}

tokio::task_local! {
    static WAITING: RefCell<Waiting>;
}

/// `work`, the names of its new files written together, all of them by its end.
pub(crate) async fn together<T>(work: impl Future<Output = T>) -> T {
    let all = async {
        let done = work.await;
        written(WAITING.with(RefCell::take)).await;
        done
    };
    WAITING.scope(RefCell::default(), all).await
}

/// The folder `dir`, with a new name in it, is written with others; `false`: now, by who asks.
pub(super) async fn waits(dir: &Path) -> bool {
    if WAITING.try_with(|_| ()).is_err() || crate::stick::on_stick(dir) {
        return false;
    }
    let full = WAITING.with(|w| {
        let mut now = w.borrow_mut();
        now.folders.insert(dir.to_path_buf());
        now.files += 1;
        let since = *now.since.get_or_insert_with(Instant::now);
        (now.files >= TOGETHER || since.elapsed() >= TOGETHER_FOR).then(|| std::mem::take(&mut *now))
    });
    if let Some(full) = full {
        written(full).await;
    }
    true
}

async fn written(w: Waiting) {
    for dir in w.folders {
        super::fresh::folder_written(dir).await;
    }
}
