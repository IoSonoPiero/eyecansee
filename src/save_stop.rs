//! Save as… stopped by "Close EyeCanSee" (Piero, 22/12): the file cut short is removed from where
//! it was going, and EyeCanSee closes, instead of waiting for a slow server to have it all. The
//! original is never touched: Save as… always writes a new file. A phone must be given the whole
//! file, so a save to one is never stopped here (`quit_jobs::SaveAs::phone`).

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use tokio::sync::watch;

use crate::replace::{BESIDE_TRIES, on_disk, write_replacing};
use crate::source::{Deletion, Error, Store, name, parent};

/// The error of a save stopped here; any other is the save's own.
pub(crate) const STOPPED: &str = "error-cancelled";

/// Bytes handed over at a time: the save stops between two pieces. Small, as SFTP sends many before
/// the first is confirmed (`sftp::IN_FLIGHT`), and the deletion waits behind them.
const PIECE: usize = 32 << 10;
/// How long a write told to stop has to end and remove its file by itself; then it is let go.
const GRACE: Duration = Duration::from_secs(2);
/// How long the file cut short is tried to be removed, on a server that does not answer or still
/// holds it open: then it may stay, said in the log. With `GRACE` three times, below
/// `quit_jobs::CLOSE_AT_MOST`.
const REMOVE_AT_MOST: Duration = Duration::from_secs(20);

/// Raised once, by "Close EyeCanSee"; one for each save.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stop(Arc<watch::Sender<bool>>);

impl Stop {
    pub(crate) fn raise(&self) {
        self.0.send_replace(true);
    }

    pub(crate) fn raised(&self) -> bool {
        *self.0.borrow()
    }

    async fn wait(&self) {
        let _ = self.0.subscribe().wait_for(|on| *on).await;
    }

    /// `f`, or `STOPPED` as soon as the save is stopped: for what writes nothing.
    async fn or<T>(&self, f: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
        tokio::select! {
            biased;
            () = self.wait() => Err(stopped()),
            r = f => r,
        }
    }
}

fn stopped() -> Error {
    (STOPPED, String::new())
}

/// What the write under way told of its new file.
#[derive(Clone, Default)]
struct Told {
    /// The files it has made: what is there is ours (`opened`).
    made: Vec<String>,
    /// The hidden one, whole, was about to get its name (`naming`).
    naming: bool,
}

tokio::task_local! {
    static TOLD: Arc<Mutex<Told>>;
}

/// The writer has made its file `path`, under a name that was free, or the hidden one it has until
/// it is whole (`replace::fresh`): told by the writers of the stores. Nothing outside a save of
/// this module.
pub(crate) fn opened(path: &str) {
    let _ = TOLD.try_with(|t| {
        let mut t = t.lock().unwrap();
        if !t.made.iter().any(|p| p == path) {
            t.made.push(path.to_string());
        }
    });
}

/// The writer's hidden file is whole, and is about to be renamed to its name, seen free.
pub(crate) fn naming() {
    let _ = TOLD.try_with(|t| t.lock().unwrap().naming = true);
}

/// `write_beside` under the first name free beside `path`, the folder's names read again.
pub(crate) async fn write_free(op: &Store, path: &str, data: Vec<u8>, stop: &Stop) -> Result<String, Error> {
    let dir = parent(path);
    let taken = stop.or(op.names(&dir)).await?;
    // Taken between the reading and the writing: not replaced either (D17).
    write_beside(op, &format!("{dir}{}", op.free_name(&taken, name(path))), data, stop).await
}

/// `replace::write_beside` that `stop` ends: then `STOPPED`, and nothing left of the file.
pub(crate) async fn write_beside(op: &Store, path: &str, data: Vec<u8>, stop: &Stop) -> Result<String, Error> {
    if matches!(op, Store::Mtp(_)) {
        return crate::replace::write_beside(op, path, data).await;
    }
    let (dir, wanted, data) = (parent(path), name(path).to_string(), Bytes::from(data));
    let mut path = path.to_string();
    for tried in 1.. {
        match write_new(op, &path, &data, stop).await {
            Err(("error-exists", _)) if tried < BESIDE_TRIES => {
                let taken = stop.or(op.names(&dir)).await?;
                path = format!("{dir}{}", op.free_name(&taken, &wanted));
            }
            r => return r.map(|()| path),
        }
    }
    unreachable!("the last try returns")
}

/// `data` as the new file `path`. Stopped with pieces left, the writer is told by an error among
/// them, as a copy cancelled, and removes its file; not done within `GRACE`, or stopped with all
/// the pieces gone (a server slow to take them), it is let go and the file removed here; unless it
/// is there whole under its own name, the answer still to come: then it is saved (FERMTA, 25/12).
async fn write_new(op: &Store, path: &str, data: &Bytes, stop: &Stop) -> Result<(), Error> {
    if stop.raised() {
        return Err(stopped());
    }
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let (told, all_sent) = (Arc::<Mutex<Told>>::default(), AtomicBool::new(false));
    let feed = async {
        for at in (0..data.len()).step_by(PIECE) {
            #[cfg(test)]
            if at == tests::HELD_AT {
                crate::source::half_way().await;
            }
            if stop.raised() {
                let _ = tx.send(Err(std::io::Error::other("stopped"))).await;
                break;
            }
            if tx.send(Ok(data.slice(at..(at + PIECE).min(data.len())))).await.is_err() {
                break;
            }
        }
        all_sent.store(!stop.raised(), Ordering::Relaxed);
        drop(tx);
    };
    // Apart, for the stack: a debug build keeps every future waited for on it.
    let written = Box::pin(write_replacing(op, path, data.len() as u64, rx, Some(false), None, None));
    let write = TOLD.scope(told.clone(), async { tokio::join!(written, feed).0 });
    let let_go = async {
        stop.wait().await;
        if !all_sent.load(Ordering::Relaxed) {
            tokio::time::sleep(GRACE).await;
        }
    };
    tokio::select! {
        biased;
        r = write => return match r {
            // The file was whole: it stays.
            Ok(_) => {
                on_disk(op, path).await;
                Ok(())
            }
            // Its name taken meanwhile is no end of ours; the caller stops before another one.
            Err(e) if stop.raised() => {
                log!("save as {path:?}: stopped, removed by its writer ({e:?})");
                Err(stopped())
            }
            Err(e) => Err(e),
        },
        () = let_go => {}
    }
    #[cfg(test)]
    tests::write_let_go();
    let told = told.lock().unwrap().clone();
    if let_go_whole(op, path, data.len() as u64, told).await {
        log!("save as {path:?}: stopped, but it was there whole: saved");
        on_disk(op, path).await;
        return Ok(());
    }
    Err(stopped())
}

/// What a write let go has made, `told` by it, removed, but the file `path` when it is there with all
/// its `size` bytes: whether it is.
async fn let_go_whole(op: &Store, path: &str, size: u64, told: Told) -> bool {
    let whole = async || tokio::time::timeout(GRACE, op.size(path)).await.is_ok_and(|s| s == Ok(size));
    let own = told.made.iter().any(|made| made == path);
    // Written under its own name: its size tells where the bytes go one after the other. Over SFTP
    // the last may be there before others, and gvfs may tell what the server has not.
    let in_order = matches!(op, Store::Ftp(_)) || (op.local_file(path).is_some() && !op.gvfs(path));
    let there = own && in_order && whole().await;
    futures_util::future::join_all(told.made.iter().filter(|made| !there || *made != path).map(|made| remove(op, made))).await;
    if told.made.is_empty() {
        // What is there, if anything, may be someone else's.
        log!("save as {path:?}: stopped before its file was seen made, nothing removed");
    }
    // Asked only now: the hidden file gone, no rename can come any more.
    there || (!own && told.naming && whole().await)
}

/// The file cut short `path`, made by this save, removed, tried again while the place holds it.
async fn remove(op: &Store, path: &str) {
    let began = std::time::Instant::now();
    let gone = tokio::time::timeout(REMOVE_AT_MOST, async {
        loop {
            let e = match op.delete(path, Deletion::Permanent).await {
                Ok(()) => break,
                Err(e) => e,
            };
            // Already removed by the place itself.
            if op.names(&parent(path)).await.is_ok_and(|n| !n.contains(name(path))) {
                break;
            }
            log!("save as {path:?}: stopped, not removed yet: {e:?}");
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    })
    .await;
    crate::job_log::ended(op, path).await;
    match gone {
        Ok(()) => log!("save as {path:?}: stopped, the file cut short removed in {:.1?}", began.elapsed()),
        Err(_) => log!("save as {path:?}: stopped, but the file cut short was not removed in {REMOVE_AT_MOST:?}: it may stay"),
    }
}

#[cfg(test)]
mod tests;
