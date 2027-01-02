//! Writing a file that leaves nothing half written at a failure (#90), and saving an image over
//! its original safely: the new file under a hidden name, the original put away as asked, the new
//! one renamed into place, everything put back at any failure. Split from `loader.rs` on 2026-11-01.

use crate::loader::SKIPPED;
use crate::source::{self, Store};
use crate::tiff_file;
use seen::Seen;

mod fresh;
pub(crate) mod in_clear;
mod in_place;
#[cfg(windows)]
mod like;
mod local;
pub(crate) mod rights;
pub(crate) mod seen;
mod together;
mod went;

/// Elsewhere than on Windows `local::keep` already gave the new file what is not content of the
/// one it replaces, before that one goes to the trash.
#[cfg(not(windows))]
mod like {
    pub(super) struct Like;
    pub(super) fn take(_: &std::path::Path, _: &std::path::Path) -> Like {
        Like
    }
    pub(super) fn give(_: &Like, _: &std::path::Path) {}
}

#[cfg(windows)]
pub(crate) use local::by_handle;
pub(crate) use fresh::{Made, call, give, hold, on_disk, stage, taken};
pub(crate) use in_place::over;
pub(crate) use together::together;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use {fresh::takes_none, in_place::tests::unplug};
#[cfg(target_os = "linux")]
pub(crate) use local::begins;
pub(crate) use local::{closed_folder, copy_in_place, in_place_there, like_old, new_hidden};
#[cfg(target_os = "linux")]
pub(crate) use local::keep;

/// Writes a file whole: as `write_file`, nothing half written left at a failure. The program
/// writes new files with `write_new` and `write_beside` (D17); the tests put their files so.
#[cfg(test)]
pub(crate) async fn write_whole(op: &Store, path: &str, data: Vec<u8>) -> Result<(), source::Error> {
    let size = data.len() as u64;
    write_file(op, path, size, whole(data), None).await
}

/// Writes a new file whole under a name seen free, from a listing that may be old: an item that
/// took the name since (another computer, after the folder was read) is never replaced, the
/// answer is "already exists" (D17, 16/12; Q42 for a paste). As a paste, it has its name only
/// once whole, where that can be done (`write_replacing`).
pub(crate) async fn write_new(op: &Store, path: &str, data: Vec<u8>) -> Result<(), source::Error> {
    write_new_from(op, path, data.len() as u64, whole(data)).await
}

/// `write_new` of `size` bytes from `chunks`.
async fn write_new_from(op: &Store, path: &str, size: u64, chunks: Chunks) -> Result<(), source::Error> {
    // Apart, for the stack: a debug build keeps every future waited for on it.
    Box::pin(write_replacing(op, path, size, chunks, Some(false), None, None)).await?;
    on_disk(op, path).await;
    Ok(())
}

/// On this computer, `path` taken for a new file while it is free, as the disk tells (an empty
/// file made with `create_new`, `transfer::claim`); under gvfs only asked. Elsewhere nothing:
/// servers and phones are asked as the file is written (`Store::write_chunks_as` with `new`). A disk
/// unplugged is said as such, not as a file that is not there (`stick::undone`).
pub(crate) async fn take_name(op: &Store, path: &str) -> Result<(), source::Error> {
    if op.gvfs(path) && op.exists(path).await {
        return Err(("error-exists", source::name(path).to_string()));
    }
    crate::stick::undone(op, path, crate::transfer::claim(op, path).await).await?;
    if op.local_file(path).is_some() && !op.gvfs(path) {
        crate::save_stop::opened(path);
    }
    Ok(())
}

/// How many times `write_beside` looks for another name, each taken as it wrote.
pub(crate) const BESIDE_TRIES: usize = 4;

/// `write_new` as `path`, or, taken meanwhile, under the first name free there then (read
/// again), as Save as… names a file whose name is taken: the path written returned.
pub(crate) async fn write_beside(op: &Store, path: &str, data: Vec<u8>) -> Result<String, source::Error> {
    let data = bytes::Bytes::from(data);
    write_beside_from(op, path, data.len() as u64, || whole(data.clone())).await
}

/// `write_beside` of `size` bytes from the chunks `chunks` gives anew for each name tried.
pub(crate) async fn write_beside_from(op: &Store, path: &str, size: u64, chunks: impl Fn() -> Chunks) -> Result<String, source::Error> {
    let (dir, wanted) = (source::parent(path), source::name(path).to_string());
    let mut path = path.to_string();
    for _ in 1..BESIDE_TRIES {
        match write_new_from(op, &path, size, chunks()).await {
            Err(("error-exists", _)) => {
                let taken = op.names(&dir).await?;
                path = format!("{dir}{}", op.free_name(&taken, &wanted));
            }
            r => return r.map(|()| path),
        }
    }
    write_new_from(op, &path, size, chunks()).await.map(|()| path)
}

/// The chunks of `data`, all of it in one.
pub(crate) fn whole(data: impl Into<bytes::Bytes>) -> Chunks {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let _ = tx.try_send(Ok(data.into()));
    rx
}

type Chunks = tokio::sync::mpsc::Receiver<std::io::Result<bytes::Bytes>>;

/// Writes a file of `size` bytes from `chunks` as `path`, leaving nothing half written at a
/// failure (issue #90): a new file is deleted (`Store::write_chunks`); a file already there keeps
/// its content until the new one is whole, written under its hidden name and then put in its
/// place, the old one deleted (`local::write_over`, `put_in_place`). `existed`: whether `path` is
/// already there, when the caller knows (`None`: asked). Where renaming is not possible or not
/// safe (gvfs, see `replace`) the new file is written over the old one as before; a paste never
/// asks for that under gvfs (`transfer::can_replace`, issue #91).
/// The folder is never read for this: what a save cut short left there is tidied up when the
/// folder is listed (`Store::recover`). Reading it for every file made a paste of 300 files over
/// SFTP take 241 s instead of 44 (2026-11-10).
/// `modified`: the date of the file, as in `write_replacing`.
pub(crate) async fn write_dated(op: &Store, path: &str, size: u64, chunks: Chunks, existed: Option<bool>, modified: Option<std::time::SystemTime>) -> Result<(), source::Error> {
    write_here(op, path, size, chunks, existed, None, modified).await.map(drop)
}

/// `write_dated` without a date.
#[cfg(test)]
pub(crate) async fn write_file(op: &Store, path: &str, size: u64, chunks: Chunks, existed: Option<bool>) -> Result<(), source::Error> {
    write_dated(op, path, size, chunks, existed, None).await
}

/// `write_file` for a paste (#377), and for any new file (`existed` false): a file of this computer replaced goes `away` (to the trash),
/// and where it went is returned; `None` deletes it for good, as `write_file`. `modified`: the
/// original's date, which a phone takes only with the file (DT), and a server before the file has its
/// name (DATSRV; `Store::write_chunks_as`).
/// A new file never has its name before it is whole, where that can be done (`fresh`, D16D);
/// elsewhere its name is taken first (`take_name`; under gvfs, where nothing takes a name for us,
/// only asked: question 24). Which of the two is asked once: a name neither taken nor given at the
/// end could be another file's. A new file that is a copy of one of this computer has its permissions (`rights::given`).
pub(crate) async fn write_replacing(op: &Store, path: &str, size: u64, chunks: Chunks, existed: Option<bool>, away: Option<source::Deletion>, modified: Option<std::time::SystemTime>) -> Result<Option<crate::replaced::Away>, source::Error> {
    let (hidden, like) = (fresh::hides(op, path), rights::here());
    let existed = match existed {
        None if hidden || like.is_some() => Some(op.exists(path).await),
        e => e,
    };
    let written = match existed {
        Some(false) if hidden => fresh::write(op, path, size, chunks, modified).await.map(|()| None),
        _ => {
            if existed == Some(false) {
                take_name(op, path).await?;
            }
            write_here(op, path, size, chunks, existed, away, modified).await
        }
    };
    if written.is_ok()
        && existed == Some(false)
        && let Some((like, new)) = like.zip(op.local_file(path))
    {
        source::off(move || like.end(&new)).await?;
    }
    written
}

/// `write_replacing`, a new file written under its own name.
async fn write_here(op: &Store, path: &str, size: u64, chunks: Chunks, existed: Option<bool>, away: Option<source::Deletion>, modified: Option<std::time::SystemTime>) -> Result<Option<crate::replaced::Away>, source::Error> {
    // A name the caller saw free: an item that took it meanwhile stays (Q42).
    let new = existed == Some(false);
    let existed = match existed {
        Some(e) => e,
        None => op.exists(path).await,
    };
    if !existed || !op.can_rename() || op.gvfs(path) {
        return op.write_chunks_as(path, size, chunks, new, modified).await.map(|()| None);
    }
    // A save of it on its way, in any window, writes the same hidden file (audit 30/12 E.29).
    let _alone = crate::save_lock::alone(op, path)?;
    if let Some(file) = op.local_file(path) {
        let (chunks, relay) = source::sized(source::name(path), size, chunks);
        return tokio::join!(local::write_over(op, path, file, (size, chunks), away), relay).0;
    }
    let _saving = crate::save_lock::saving(op, vec![path.to_string()]);
    let (new, old) = (source::save_names(path).0, source::aside_name(path));
    no_link(op, &new).await?;
    let r = match op.write_chunks_as(&new, size, chunks, false, modified).await {
        Ok(()) => put_in_place(op, &new, path, &old).await,
        Err(e) => Err(of_the_file(path, e)),
    };
    // The file there may be another one now: the copy kept of the one opened is no longer it
    // (#357; audit 6/12 T.4). After the change, so that no read meanwhile keeps the old one again.
    crate::open_copy::forget(op, path);
    r.map(|()| None)
}

/// `arrived::NOT_WHOLE` of a save: what did not arrive is no copy, and the original is still there.
const SAVE_NOT_WHOLE: &str = "error-save-not-whole";

/// The error `e` of the new file of `path`, written under its hidden name: where it says a name, that of
/// `path` (a phone that refuses it, 24/12; a server that cut it, RILDUB R08.3).
fn of_the_file(path: &str, e: source::Error) -> source::Error {
    let named = [crate::mtp::NAME_REFUSED, crate::mtp::UNEXPLAINED, source::arrived::NOT_WHOLE].contains(&e.0);
    if named { (e.0, source::name(path).to_string()) } else { e }
}

/// A link under the hidden name `new` goes before the new file is written there, and not where it leads (`local::no_link`).
/// On SFTP too; FTP does not say what is a link, a phone has none.
async fn no_link(op: &Store, new: &str) -> Result<(), source::Error> {
    if let Some(file) = op.local_file(new) {
        return match local::no_link(&file) {
            Err(e) => Err(local::at_aside(&file, "write", e).await),
            Ok(()) => Ok(()),
        };
    }
    if op.is_link(new).await.unwrap_or(false) {
        op.delete(new, source::Deletion::Permanent).await?;
    }
    Ok(())
}

/// On a phone or a server, the new file `new`, whole, takes the place of `path`, which is deleted.
/// - SFTP with `posix-rename@openssh.com` (OpenSSH and most servers): one rename over it.
/// - Phone: the original deleted, then the new file renamed (`Phone::put_in_place`).
/// - FTP: one rename over it where the server replaces the file (issue #92: the four more
///   commands per file of the way below made a folder merge twice as slow); where it refuses,
///   learnt at the first file (`ftp::Server::rename_over`), as other servers.
/// - Other servers: the original renamed aside as `old`, the new file renamed in, `old` deleted;
///   at a failure the original gets its name back (`undo`). `old` is `source::aside_name`, never
///   the hidden name of a save's original: one left by a save cut short may be the only copy of
///   the image as it was, and a paste never touches it (issue #91).
async fn put_in_place(op: &Store, new: &str, path: &str, old: &str) -> Result<(), source::Error> {
    // Of a paste: changed since the answer, `path` stays (INCSOS).
    if let Err(e) = seen::asked().still(path, op.stamp(path)).await {
        let _ = op.delete(new, source::Deletion::Permanent).await;
        return Err(e);
    }
    let r = match op {
        Store::Sftp(server) => server.rename_over(new, path).await,
        Store::Ftp(server) => server.rename_over(new, path).await,
        Store::Mtp(phone) => return phone.put_in_place(new, path).await,
        _ => None,
    };
    if let Some(r) = r {
        if r.is_err() {
            let _ = op.delete(new, source::Deletion::Permanent).await;
        }
        return r;
    }
    let mut sides = crate::aside_back::Sides::of(op, path).await;
    let named = match aside(op, path, old).await {
        Ok(moved) => {
            sides.aside(op).await;
            raw_rename(op, new, path).await.map(|()| moved)
        }
        Err(e) => Err(e),
    };
    match named {
        Err(e) => {
            undo(op, path, new, old).await;
            sides.back_or_with(op, old).await;
            Err(e)
        }
        Ok(true) => {
            #[cfg(test)]
            crate::aside_back::tests::in_place();
            if let Err(e) = op.delete(old, source::Deletion::Permanent).await {
                log!("save {path:?}: original kept as {old:?}: {e:?}");
                sides.back_or_with(op, old).await;
            } else {
                sides.back(op).await;
            }
            Ok(())
        }
        Ok(false) => {
            sides.back(op).await;
            Ok(())
        }
    }
}

/// The original `path` renamed `old`; false if it is not there any more (gone since it was seen).
/// Looked at only when the rename fails: a file already under `old`, put aside by a paste cut
/// short after its new version took the name, is first given a free name, seen again (D328).
pub(crate) async fn aside(op: &Store, path: &str, old: &str) -> Result<bool, source::Error> {
    let Err(e) = raw_rename(op, path, old).await else { return Ok(true) };
    match (op.exists(path).await, op.exists(old).await || op.unlisted(old).await) {
        (true, true) => {
            crate::aside_back::make_way(op, path).await?;
            raw_rename(op, path, old).await.map(|()| true)
        }
        // The rename was done, its answer lost with the connection.
        (false, true) => Ok(true),
        (false, false) => Ok(false),
        (true, false) => Err(e),
    }
}

/// `from` renamed `to` (a path of the same folder) on a server without reading the folder first to
/// see whether `to` is free: the server refuses, or is asked for `to` alone (`ftp::Server::rename`).
pub(crate) async fn raw_rename(op: &Store, from: &str, to: &str) -> Result<(), source::Error> {
    #[cfg(test)]
    crate::aside_back::tests::before_a_step();
    match op {
        Store::Sftp(server) => server.rename(from, to).await,
        Store::Ftp(server) => server.rename(from, to).await,
        _ => op.rename(from, source::name(to)).await.map(|_| ()),
    }
}

/// "Save" of a picture whose turn would decode it and that would need more than half of the
/// memory (`save_back::turn_too_large`, Piero, 21/11/2026): the error, with the memory needed
/// as its detail. The viewer asks whether to save it anyway; the grid leaves it out and names it.
pub(crate) const TOO_LARGE: &str = "save-too-large";

/// The image read and turned in its own format, and whether it lost quality. Unless `anyway`, one
/// too large for the memory, once decoded or, of a TIFF turned by its pages, with the new file, is
/// not turned (`TOO_LARGE`); a JPEG turned without re-encoding never is. Of a TIFF of several pages the page `only` (from 0), or all of them.
#[cfg(test)]
pub(crate) async fn turned(op: &Store, path: &str, (turn, only): (crate::transform::Turn, Option<usize>), anyway: bool) -> Result<(Vec<u8>, bool), source::Error> {
    turned_for(op, path, (turn, only), anyway, crate::thumb_memory::ram()).await
}

/// `turned` on a computer with `ram` bytes of memory.
#[cfg(test)]
async fn turned_for(op: &Store, path: &str, (turn, only): (crate::transform::Turn, Option<usize>), anyway: bool, ram: u64) -> Result<(Vec<u8>, bool), source::Error> {
    let bytes = read_for(op, path, turn, anyway, ram).await?;
    turned_bytes(bytes, path, turn, only).await
}

/// The bytes of `path` for `turned_bytes`. Unless `anyway`, one too large for the memory, once
/// decoded or, of a TIFF turned by its pages, with the new file, is not read (`TOO_LARGE`); a JPEG
/// turned without re-encoding always is.
pub(crate) async fn read_to_turn(op: &Store, path: &str, turn: crate::transform::Turn, anyway: bool) -> Result<Vec<u8>, source::Error> {
    read_for(op, path, turn, anyway, crate::thumb_memory::ram()).await
}

/// The copy kept while the picture is open (`open_copy`), else read from its source; the
/// memory minded for both (audit E.6).
async fn read_for(op: &Store, path: &str, turn: crate::transform::Turn, anyway: bool, ram: u64) -> Result<Vec<u8>, source::Error> {
    Ok(match crate::open_copy::kept(op, path).await {
        Some(bytes) if anyway => bytes,
        Some(bytes) => match too_large_to_turn(&bytes, bytes.len() as u64, source::name(path), turn, ram) {
            Some(need) => return Err((TOO_LARGE, need.to_string())),
            None => bytes,
        },
        None if anyway => op.read(path).await?,
        None => to_turn(op, path, turn, ram).await?,
    })
}

/// The file `bytes` (at `path`) turned in its own format, and whether it lost quality. Of a TIFF of
/// several pages the page `only` (from 0), or all of them.
pub(crate) async fn turned_bytes(bytes: Vec<u8>, path: &str, turn: crate::transform::Turn, only: Option<usize>) -> Result<(Vec<u8>, bool), source::Error> {
    use crate::save_back::pages;
    if pages::in_pages(&bytes, source::name(path)) {
        let made = tokio::task::spawn_blocking(move || pages::turned(&bytes, turn, only)).await.map_err(|e| ("error-detail", e.to_string()))?;
        return made.map(|out| (out, false)).map_err(|e| e.source());
    }
    rewritten(bytes, path, move |bytes, name| crate::save_back::turned_file(bytes, name, turn)).await
}

/// The memory the turn of the file `bytes` (`size` bytes, `bytes` its start or all of it)
/// needs, when more than half of `ram`; `None` for a file that is not turned at all (`SKIPPED`
/// after, by `rewritten`). A TIFF turned by its pages is not decoded, but is held whole with the
/// new one (`rewrite::too_large`), as a TIFF of one picture at the least.
fn too_large_to_turn(bytes: &[u8], size: u64, name: &str, turn: crate::transform::Turn, ram: u64) -> Option<u64> {
    use crate::encode::Format;
    let whole = bytes.len() as u64 >= size;
    // From its start it is not known whether it is turned by its pages.
    if tiff_file::is_tiff(bytes) && (!whole || crate::save_back::pages::in_pages(bytes, name)) {
        let tiff = Format::of_file(&crate::inside::real_name(bytes, name)) == Some(Format::Tiff);
        return tiff_file::rewrite::too_large(size, ram).filter(|_| tiff);
    }
    let skipped = whole && !crate::save_back::can_turn_in_place(bytes, name) && !crate::ultrahdr::turns_whole(bytes);
    if skipped { None } else { crate::save_back::turn_too_large(bytes, size, name, turn, ram) }
}

/// The bytes of `path` to turn, unless the turn decodes them and they need more than half of
/// `ram` (`TOO_LARGE`); not for a file that is not turned at all (`SKIPPED` after, by `rewritten`).
async fn to_turn(op: &Store, path: &str, turn: crate::transform::Turn, ram: u64) -> Result<Vec<u8>, source::Error> {
    let name = source::name(path);
    let too_large = |bytes: &[u8], size| too_large_to_turn(bytes, size, name, turn, ram);
    crate::view_memory::read_unless_too_large(op, path, None, too_large).await.map_err(|e| match e {
        crate::view_memory::NotRead::TooLarge(need) => (TOO_LARGE, need.to_string()),
        crate::view_memory::NotRead::Failed(e) => e,
    })
}

/// The file `bytes` (at `path`) passed to `make` (in the background), which gives the file to
/// write and whether it lost quality; `SKIPPED`, with its name and its real one ("name\u{1}real",
/// `inside::real_name`), if it cannot be written back over itself. An
/// Ultra HDR photo or a Motion Photo passes: flips and quarter turns keep its gain map and video.
async fn rewritten<T: Send + 'static>(bytes: Vec<u8>, path: &str, make: impl FnOnce(&[u8], &str) -> Result<T, String> + Send + 'static) -> Result<T, source::Error> {
    let name = source::name(path).to_string();
    tokio::task::spawn_blocking(move || {
        if !crate::save_back::can_turn_in_place(&bytes, &name) && !crate::ultrahdr::turns_whole(&bytes) {
            let real = crate::inside::real_name(&bytes, &name).into_owned();
            return Err((SKIPPED, format!("{name}\u{1}{real}")));
        }
        make(&bytes, &name).map_err(|e| ("error-detail", e))
    })
    .await
    .map_err(|e| ("error-detail", e.to_string()))?
}

/// Writes `data` over the image `path`; the original goes as `how` says, under its own name.
/// Nothing is written where renaming is not possible. At every failure, and if the app closes
/// half way (`Store::recover`), the image keeps a visible file under its name: the original, put
/// back from its hidden copy if it had already left.
/// Never under gvfs (issue #45): for seconds after a rename gvfs-mtp still answers that the old
/// name exists, and a rename onto that name can delete the file that left it (seen with test files
/// on a phone, 2026-11-04). The app offers "Save as…" there instead (`Loader::no_overwrite`).
///
/// Nor over a file that is no longer the one it was made from (`seen`).
///
/// `strict`, for the editor's "Overwrite the original": the original must reach its trash.
/// When it cannot go into the `.EyeCanSee-trash` folder (it cannot be made, no permission), the
/// new image leaves its name again and the original gets it back: nothing changed, and the error
/// says why (otherwise it stays hidden, and goes at the next start or the next save: `save_left`).
pub(crate) async fn replace_seen(op: &Store, path: &str, data: Vec<u8>, how: source::Deletion, strict: bool, seen: Option<&Seen>) -> Result<(), source::Error> {
    can_replace(op, path).await?;
    let data = bytes::Bytes::from(data);
    // One whose pages are not all there does not even leave this computer.
    let reread = if tiff_file::is_tiff(&data) { Some(Reread::tiff(data.clone(), tiff_file::rewrite::whole(&data).map_err(|e| e.source())?)) } else { None };
    let (size, seen) = (data.len() as u64, seen.map(|seen| (seen, Some(data.clone()))));
    swap(op, path, |new| async move { op.write_chunks(&new, size, whole(data)).await }, reread, how, strict, seen).await.map(|_| ())
}

/// `replace_seen` over whatever file is there: the tests put their files so.
#[cfg(test)]
pub(crate) async fn replace(op: &Store, path: &str, data: Vec<u8>, how: source::Deletion) -> Result<(), source::Error> {
    replace_seen(op, path, data, how, false, None).await
}

/// As `replace`, `strict`.
#[cfg(test)]
pub(crate) async fn replace_keeping(op: &Store, path: &str, data: Vec<u8>, how: source::Deletion) -> Result<(), source::Error> {
    replace_seen(op, path, data, how, true, None).await
}

/// As `replace_seen`, the new file a local `file`, sent a MB at a time: a video turned (#125), too
/// large to hold in memory.
pub(crate) async fn replace_with_file(op: &Store, path: &str, file: &std::path::Path, how: source::Deletion, seen: &Seen) -> Result<(), source::Error> {
    can_replace(op, path).await?;
    let write = |new: String| async move { crate::batch::upload(op, &new, file, || false, |_| {}).await.map_err(|e| crate::fault::refused_name(&e.to_string()).unwrap_or_else(|| ("error-detail", e.to_string()))) };
    swap(op, path, write, None, how, false, Some((seen, None))).await.map(|_| ())
}

/// `replace_with_file` on this computer, the new file written once, by `write`, beside the original: it is
/// given its hidden file, empty. Then on the disk before the original is touched, as one sent there.
pub(crate) async fn replace_written<W: Future<Output = Result<(), source::Error>>>(op: &Store, path: &str, write: impl FnOnce(std::path::PathBuf) -> W, how: source::Deletion, seen: &Seen) -> Result<(), source::Error> {
    can_replace(op, path).await?;
    let said = |e: std::io::Error| crate::fault::refused_name(&e.to_string()).unwrap_or_else(|| ("error-detail", e.to_string()));
    let made = |new: String| async move {
        let Some(file) = op.local_file(&new) else { return Err(("error-detail", new)) };
        write(file.clone()).await?;
        source::off(move || std::fs::File::options().write(true).open(&file).and_then(|f| source::fat_names::new_on_disk(&f, &file))).await?.map_err(said)
    };
    swap(op, path, made, None, how, false, Some((seen, None))).await.map(|_| ())
}

/// Whether the original is still the file the new one was made from, asked right before it is
/// touched: with nothing for a file of this computer, looked at by its size and time; with its
/// bytes just read for one of a phone or a server. When it is not, the text id of what is said
/// (`save_back::pages::changed`).
pub(crate) type Still = std::sync::Arc<dyn Fn(Option<&[u8]>) -> Result<(), &'static str> + Send + Sync>;

/// As `replace_seen` and `strict`, for a PDF made anew with some of its pages (`pdf_pages`): the new file is
/// read again before the original is touched, as a TIFF's, and the original only while it is
/// `still` the file the new one was made from. Gives where the original went, for Undo; `None`: it
/// was deleted for good, or it is on a phone or a server.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(crate) async fn replace_pdf(op: &Store, path: &str, data: bytes::Bytes, how: source::Deletion, still: Still) -> Result<Option<crate::replaced::Away>, source::Error> {
    replace_read_again(op, path, data, how, Some(still)).await
}

/// As `replace_seen` and `strict`, the new file read again before the original is touched, whatever it is:
/// for a version kept since an earlier start, which goes away once this one is there
/// (`kept/start.rs`).
pub(crate) async fn replace_checked(op: &Store, path: &str, data: bytes::Bytes, how: source::Deletion) -> Result<(), source::Error> {
    replace_read_again(op, path, data, how, None).await.map(drop)
}

async fn replace_read_again(op: &Store, path: &str, data: bytes::Bytes, how: source::Deletion, still: Option<Still>) -> Result<Option<crate::replaced::Away>, source::Error> {
    can_replace(op, path).await?;
    let (size, reread) = (data.len() as u64, Reread::bytes(data.clone(), still));
    swap(op, path, |new| async move { op.write_chunks(&new, size, whole(data)).await }, Some(reread), how, true, None).await
}

/// What a file just written must be when it is read again, before the original is touched: a
/// document of several pages, a TIFF (#439).
struct Reread {
    /// The bytes written, and how many pages they have.
    made: bytes::Bytes,
    pages: usize,
    /// How many pages there are in the bytes read, for the error (0: not a file of its kind).
    count: fn(&[u8]) -> usize,
    /// The error of a file not whole: the pages it should have, and those found.
    error: fn(usize, usize) -> source::Error,
    /// Asked last, before the original is touched (`replace_pdf`).
    still: Option<Still>,
}

impl Reread {
    fn tiff(made: bytes::Bytes, pages: usize) -> Self {
        let count = |read: &[u8]| tiff_file::rewrite::whole(read).unwrap_or(0);
        Reread { made, pages, count, error: |expected, found| tiff_file::Error::Check { expected, found }.source(), still: None }
    }

    /// By its bytes alone: a PDF, whose pages were counted by the engine that made it, or any file.
    fn bytes(made: bytes::Bytes, still: Option<Still>) -> Self {
        Reread { made, pages: 0, count: |_| 0, error: |_, _| ("tiff-error-check", String::new()), still }
    }
}

/// The file just written as `new`, read again: its bytes are those of `made`, with its pages. On a
/// phone or a server too, where it costs reading it all: what it takes the place of may be the only
/// copy of a document (#439).
async fn read_again(op: &Store, new: &str, Reread { made, pages, count, error, .. }: &Reread) -> Result<(), source::Error> {
    let read = op.read(new).await?;
    if read == made[..] {
        return Ok(());
    }
    let found = count(&read);
    log!("save: {new:?} read again: {} bytes for {}, {found} pages for {pages}", read.len(), made.len());
    Err(error(*pages, found))
}

/// The original at `path` is `still` the one the new file was made from; an error otherwise, also
/// when it is no longer there or cannot be read.
async fn untouched(op: &Store, path: &str, still: &Still) -> Result<(), source::Error> {
    let same = match op.local_file(path) {
        Some(_) => still(None),
        None => still(Some(&op.read(path).await?)),
    };
    same.map_err(|id| (id, source::name(path).to_string()))
}

/// Whether `path` can be saved over here (`replace`).
async fn can_replace(op: &Store, path: &str) -> Result<(), source::Error> {
    // Only the tests' stores (OpenDAL's memory) cannot rename: the program opens `fs` only.
    if !op.can_rename() {
        return Err(("error-detail", path.to_string()));
    }
    if op.gvfs(path) {
        return Err(("error-save-gvfs", path.to_string()));
    }
    // Issue #47: the change would stay in a copy Windows can delete, not reach the phone.
    if op.temp_copy(path) {
        return Err(("error-save-temp-copy", path.to_string()));
    }
    if let Some(file) = op.local_file(path) {
        local::writable(&file).await?;
    }
    Ok(())
}

tokio::task_local! {
    /// Done by `swap` as soon as the new file has its name and nothing can take it back: the copy of
    /// it on this computer goes (`kept::until_in_place`).
    pub(crate) static IN_PLACE: Box<dyn Fn() + Send + Sync>;
}

/// The new file written by `write` (given its hidden name) and put in the place of the original,
/// which goes as `how` says. With `reread` (`read_again`) the new file is read again before the
/// original is touched, and with its `still` the answer is where the original went. With `seen`, and
/// the bytes of the new file when they are in memory, only over the file it was made from.
async fn swap<W: Future<Output = Result<(), source::Error>>>(op: &Store, path: &str, write: impl FnOnce(String) -> W, reread: Option<Reread>, how: source::Deletion, strict: bool, seen: Option<(&Seen, Option<bytes::Bytes>)>) -> Result<Option<crate::replaced::Away>, source::Error> {
    let _alone = crate::save_lock::alone(op, path)?;
    let mut saving = crate::save_lock::saving(op, vec![path.to_string()]);
    let own = source::name(path);
    let (new, old) = source::save_names(path);
    let new = match op.local_file(path) {
        Some(photo) => {
            let own = own.to_string();
            source::parent(path) + &source::off(move || source::fat_names::new_name(&photo, &own)).await?
        }
        None => new,
    };
    no_link(op, &new).await?;
    // A failed write leaves nothing (`Store::write_chunks`), the original untouched.
    local::write_hidden(op, path, &new, write).await.map_err(|e| match of_the_file(path, e) {
        (source::arrived::NOT_WHOLE, name) => (SAVE_NOT_WHOLE, name),
        e => e,
    })?;
    #[cfg(test)]
    seen::meanwhile::run(path);
    if let Some(reread) = &reread
        && let Err(e) = read_again(op, &new, reread).await
    {
        let gone = op.delete(&new, source::Deletion::Permanent).await;
        log!("save {path:?}: not whole, the original left there; the new file removed: {gone:?}");
        return Err(e);
    }
    let still = reread.as_ref().and_then(|r| r.still.as_ref());
    let same = match (still, &seen) {
        (Some(still), _) => untouched(op, path, still).await,
        (None, Some((seen, made))) => seen.still(op, path, made.as_deref()).await,
        (None, None) => Ok(()),
    };
    if let Err(e) = same {
        let gone = op.delete(&new, source::Deletion::Permanent).await;
        log!("save {path:?}: {e:?}: nothing written; the new file removed: {gone:?}");
        return Err(e);
    }
    let watch = if still.is_some() { went::Watch::new(op, path, how).await } else { None };
    let mut left = leave(op, path, &old, how, strict).await;
    // An original left by an earlier save cut short after its new version took the name goes first
    // (`make_room`), then this one leaves. Looked for only when needed: the
    // folder is not read for every save. Asked itself too, where a listing leaves it out (#459).
    if left.is_err() && (op.exists(&old).await || op.unlisted(&old).await) && op.exists(path).await {
        left = match make_room(op, path, &old, how).await {
            Ok(()) => leave(op, path, &old, how, strict).await,
            Err(e) => Err(e),
        };
    }
    let named = match left {
        Ok(()) => op.rename(&new, own).await.map(|_| ()),
        Err(e) => Err(e),
    };
    if let Err(e) = named {
        undo(op, path, &new, &old).await;
        return crate::stick::undone(op, path, Err(e)).await;
    }
    let back_if_refused = strict && how == source::Deletion::TrashFolder;
    if !back_if_refused {
        let _ = IN_PLACE.try_with(|done| done());
    }
    let watch = if let Some(watch) = watch { watch.held().await } else { None };
    if how == source::Deletion::Permanent {
        saving.over(op, path, &old).await;
    }
    #[cfg(test)]
    {
        crate::aside_back::tests::in_place();
        seen::meanwhile::run(&format!("in place {path}"));
    }
    // The new image is in place: if the original cannot go, it stays hidden until the next start
    // or the next save (`save_left`), or (`strict`) everything goes back as it was.
    if let Err(e) = put_away(op, &old, own, how).await {
        log!("save {path:?}: original kept as {old:?}: {e:?}");
        if back_if_refused {
            back(op, path, &new, &old).await;
            return Err(trash_failed(e));
        }
    }
    Ok(if let Some(watch) = watch { watch.went().await } else { None })
}

/// The original leaves its name and waits as `old`. To the system trash it goes now with its own
/// name (restoring it from there gives it back), `old` being a second name of it. If the trash
/// refuses it while it is still there, the second name just made goes again (#202): left, it was
/// taken for what a save cut short leaves, and shown as "a (2).jpg" at every try.
async fn leave(op: &Store, path: &str, old: &str, how: source::Deletion, strict: bool) -> Result<(), source::Error> {
    match how {
        source::Deletion::SystemTrash => {
            op.link_or_copy(path, old).await?;
            // The library of the trash says a stick pulled out in its own words.
            let r = crate::stick::undone(op, path, op.delete(path, how).await).await;
            if r.is_err() && op.exists(path).await {
                let gone = op.delete(old, source::Deletion::Permanent).await;
                log!("save {path:?}: refused by the trash, second name {old:?} removed: {gone:?}");
            }
            r.map_err(|e| if strict { trash_failed(e) } else { e })
        }
        _ => op.rename(path, source::name(old)).await.map(|_| ()),
    }
}

/// The original could not go to the trash: said plainly, with why when the system's text says it
/// in the user's language (`fault::recognise`); the id and the raw text to the log ("(error-detail:
/// …)" reached the user, Fable 7/12).
fn trash_failed(e: source::Error) -> source::Error {
    log!("trash refused the original: {} {}", e.0, e.1);
    ("error-trash-failed", e.1)
}

/// The new image, already under the original's name, leaves it again; the original, waiting as
/// `old`, gets it back; the new image goes.
async fn back(op: &Store, path: &str, new: &str, old: &str) {
    let r = source::given_back(async {
        op.rename(path, source::name(new)).await?;
        op.rename(old, source::name(path)).await?;
        op.delete(new, source::Deletion::Permanent).await
    })
    .await;
    log!("save {path:?}: put back as it was: {r:?}");
    if r.is_err() {
        op.left_aside(old);
    }
}

/// After a failed step of `swap`: the original back under its name if that is free (never over
/// another file), the new file gone. The hidden files are asked themselves where the listing leaves
/// them out (`Store::unlisted`, #459). An original that may stay hidden, the server gone, is
/// remembered for the next listing of its folder (`Store::left_aside`).
pub(crate) async fn undo(op: &Store, path: &str, new: &str, old: &str) {
    let names = op.names(&source::parent(path)).await;
    let listed = |p: &str| names.as_ref().is_ok_and(|n| n.contains(source::name(p)));
    let mut left = names.is_err();
    if names.is_ok() && !listed(path) && (listed(old) || op.unlisted(old).await) {
        let r = source::given_back(op.rename(old, source::name(path))).await;
        log!("save {path:?}: original back: {r:?}");
        left = r.is_err();
    }
    if left {
        op.left_aside(old);
    }
    if listed(new) || op.unlisted(new).await {
        let _ = op.delete(new, source::Deletion::Permanent).await;
    }
}

/// An original left by an earlier save cut short: where a deletion would send it. To the system
/// trash under a free name one can see ("a (2).jpg"), not deleted for good: it may be the only copy
/// of the original left, and Restore would give back a hidden file under its hidden name (issue #91).
/// If the trash refuses it, it stays in its folder under that name, where it can be seen; or hidden
/// as it was (`hide_again`: a listing, which would show a file that comes from no one's request).
pub(crate) async fn put_away_leftover(op: &Store, old: &str, own: &str, how: source::Deletion, hide_again: bool) -> Result<(), source::Error> {
    if how != source::Deletion::SystemTrash {
        return put_away(op, old, own, how).await;
    }
    let dir = source::parent(old);
    let shown = op.free_name(&op.names(&dir).await?, own);
    let shown = op.rename(old, &shown).await?;
    let r = op.delete(&shown, how).await;
    if r.is_err() && hide_again {
        let back = op.rename(&shown, source::name(old)).await;
        log!("save: {old:?} refused by the trash, hidden again: {back:?}");
    }
    r
}

/// The original `old`, left by an earlier save of `path` cut short, out of the way of this one, whose
/// original goes `how`. Never for good: nothing says any more that it was surely replaced
/// (`save_lock::saving`, SALEDI). With no trash that takes it, it is seen again under a free name.
async fn make_room(op: &Store, path: &str, old: &str, how: source::Deletion) -> Result<(), source::Error> {
    let own = source::name(path);
    // It may have the same bytes as the photo: in a trash, a copy and a deletion on a stick, they would go (K30b.3).
    if let (Some(left), Some(photo)) = (op.local_file(old), op.local_file(path))
        && source::off(move || source::fat_names::shared(&left, Some(&photo))).await?
    {
        return op.rename(old, source::name(&crate::trash::copy_name(path))).await.map(drop);
    }
    let trash = if how == source::Deletion::Permanent { crate::save_left::kept(op, path) } else { how };
    if let Err(e) = put_away_leftover(op, old, own, trash, false).await {
        log!("save {path:?}: no trash for {old:?}, left by an earlier save: {e:?}");
        if op.exists(old).await || op.unlisted(old).await {
            op.shown_again(&source::parent(path), old, own).await?;
        }
    }
    Ok(())
}

/// The original, waiting as `old`, goes as `how` says, under its own name `own`. With the system
/// trash it is already there and `old` is only a second name.
async fn put_away(op: &Store, old: &str, own: &str, how: source::Deletion) -> Result<(), source::Error> {
    match how {
        source::Deletion::TrashFolder => op.to_trash_folder(old, own).await,
        _ => {
            if let Some(file) = op.local_file(old)
                && source::off(move || source::fat_names::shared(&file, None)).await?
            {
                return Ok(());
            }
            op.delete(old, source::Deletion::Permanent).await
        }
    }
}

#[cfg(test)]
mod meanwhile_tests;
#[cfg(test)]
mod pdf_tests;
#[cfg(test)]
pub(crate) mod private_tests;
#[cfg(test)]
mod tiff_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Deletion;

    /// Save copy on a stick pulled out: said of the disk, not as a file that is not there; with the disk
    /// there (a file where the folder was) the error is as it came.
    #[test]
    fn a_new_file_on_a_stick_pulled_out_says_the_disk() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for pulled in [true, false] {
            let dir = std::env::temp_dir().join(format!("eyecansee-new-on-stick-{pulled}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("stick")).unwrap();
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
            if pulled {
                crate::stick::pretend::pull(&op.local_file("stick").unwrap());
            } else {
                std::fs::remove_dir(dir.join("stick")).unwrap();
                std::fs::write(dir.join("stick"), "").unwrap();
            }
            let e = rt.block_on(write_new(&op, "stick/copy.jpg", b"made up".to_vec())).unwrap_err();
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(e == ("error-detail", crate::stick::GONE.to_string()), pulled, "{e:?}");
            for (lang, said) in [("en", "The disk was disconnected."), ("it", "Il disco è stato scollegato.")] {
                assert_eq!(crate::i18n::I18n::new(lang).error(e.0, &e.1) == said, pulled, "{lang}: {e:?}");
            }
        }
    }

    /// D17 (16/12): Save as… under a name free in a listing read before, taken since by another
    /// computer: on this computer, on an FTP server and on a phone what is there stays, the new
    /// file goes under the first name free then (on SFTP: `sftp::tests`). FTP: `ftp::tests::fake`,
    /// `/loop/a.jpg`; phone: mtp-rs's virtual phone, made of a folder of this computer.
    #[test]
    fn d17_save_as_onto_a_name_taken_since_goes_beside() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        // This computer: `a.jpg` there, and `a (2).jpg` too, taken as the first one was refused.
        let dir = std::env::temp_dir().join(format!("eyecansee-d17-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/a.jpg"), b"theirs").unwrap();
        let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let written = rt.block_on(write_beside(&disk, "p/a.jpg", b"ours".to_vec()));
        let read = |n: &str| std::fs::read(dir.join(n)).ok();
        let on_disk = (written, read("p/a.jpg"), read("p/a (2).jpg"));
        // Free: written under its name, nothing read.
        let free = rt.block_on(write_beside(&disk, "p/b.jpg", b"ours".to_vec()));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(on_disk, (Ok("p/a (2).jpg".to_string()), Some(b"theirs".to_vec()), Some(b"ours".to_vec())), "this computer");
        assert_eq!(free, Ok("p/b.jpg".to_string()));
        // FTP.
        let (target, seen) = crate::ftp::tests::fake::start();
        let ftp = Store::Ftp(crate::ftp::Server::shared(target));
        let written = rt.block_on(write_beside(&ftp, "loop/a.jpg", b"ours".to_vec()));
        assert_eq!(written, Ok("loop/a (2).jpg".to_string()), "FTP");
        assert_eq!(*seen.stors.lock().unwrap(), ["/loop/a (2).jpg"], "FTP: written over");
    }

    /// `d17_save_as_onto_a_name_taken_since_goes_beside` on mtp-rs's virtual phone.
    #[test]
    fn d17_save_as_onto_a_name_taken_since_goes_beside_on_a_phone() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-d17-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("phone/Pictures")).unwrap();
        std::fs::write(root.join("phone/Pictures/x.jpg"), "theirs").unwrap();
        let serial = format!("eyecansee-test-d17-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let written = rt.block_on(write_beside(&phone, "Internal storage/Pictures/x.jpg", b"ours".to_vec()));
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        let read = |n: &str| std::fs::read_to_string(root.join("phone/Pictures").join(n)).ok();
        let there = (read("x.jpg"), read("x (2).jpg"));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(written, Ok("Internal storage/Pictures/x (2).jpg".to_string()));
        assert_eq!(there, (Some("theirs".to_string()), Some("ours".to_string())));
    }

    /// A picture open from a phone or a server (here a store that is not this computer's disk) is
    /// kept on this computer while it is open: Save of the viewer turns it from that copy, without
    /// reading it again from the phone or the server (Piero, 23/11/2026: 213 MB downloaded again).
    #[test]
    fn viewer_save_reads_the_open_copy() {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let op = Store::Dal(dal.clone());
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(64, 48).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(dal.write("dcim/open-copy.jpg", jpeg)).unwrap();
        // The viewer opens it.
        rt.block_on(crate::view_memory::read(&op, "dcim/open-copy.jpg", None, crate::view_memory::Use::View, false)).unwrap();
        crate::source::BYTES_READ.with(|n| n.set(0));
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        rt.block_on(turned(&op, "dcim/open-copy.jpg", (turn, None), false)).unwrap();
        assert_eq!(crate::source::BYTES_READ.with(std::cell::Cell::get), 0, "read again from the phone or the server");
    }

    /// The file changed on the phone or the server after the viewer read it (another program put
    /// another photo under its name): Save turns the file as it is now, not the copy kept from
    /// before, which would take the new photo's place (audit E.6 a).
    #[test]
    fn viewer_save_reads_a_changed_file_again() {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let op = Store::Dal(dal.clone());
        let jpeg = |w, h| {
            let mut b = Vec::new();
            image::DynamicImage::new_rgb8(w, h).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg).unwrap();
            b
        };
        let path = "dcim/open-copy-changed.jpg";
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(dal.write(path, jpeg(64, 48))).unwrap();
        rt.block_on(crate::view_memory::read(&op, path, None, crate::view_memory::Use::View, false)).unwrap();
        rt.block_on(dal.write(path, jpeg(32, 16))).unwrap();
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        let (bytes, _) = rt.block_on(turned(&op, path, (turn, None), false)).unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (16, 32), "the photo of before turned in place of the new one");
    }

    /// Audit 6/12 T.4 (#357): a picture open from a phone, then another one of the same size
    /// pasted over it ("Replace"). The copy kept on this computer is no longer the file: Save of
    /// the viewer must not turn the picture of before in place of the one pasted. On mtp-rs's
    /// virtual phone, which renames as phones do (the way of a paste over a file on phones and
    /// servers).
    #[test]
    fn a_paste_over_an_open_picture_drops_its_copy() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let bmp = |rgb: [u8; 3]| {
            let mut b = Vec::new();
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 48, image::Rgb(rgb))).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Bmp).unwrap();
            b
        };
        let (before, pasted) = (bmp([200, 0, 0]), bmp([0, 0, 200]));
        assert_eq!(before.len(), pasted.len());
        let root = std::env::temp_dir().join(format!("eyecansee-t4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("phone/DCIM")).unwrap();
        std::fs::write(root.join("phone/DCIM/a.bmp"), &before).unwrap();
        let serial = format!("eyecansee-test-t4-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let path = "Internal storage/DCIM/a.bmp";
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let opened = rt.block_on(crate::view_memory::read(&op, path, None, crate::view_memory::Use::View, false)).is_ok();
        let kept_before = rt.block_on(crate::open_copy::kept(&op, path)).is_some();
        let size = pasted.len() as u64;
        let r = rt.block_on(write_replacing(&op, path, size, whole(pasted.clone()), Some(true), None, None));
        let kept = rt.block_on(crate::open_copy::kept(&op, path));
        let on_phone = std::fs::read(root.join("phone/DCIM/a.bmp")).unwrap();
        crate::open_copy::forget(&op, path);
        drop((op, rt));
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(opened && kept_before, "the picture opened and kept on this computer");
        assert!(r.is_ok(), "{r:?}");
        assert!(on_phone == pasted, "the paste replaced the file on the phone");
        assert!(kept.is_none_or(|k| k == pasted), "the copy of the picture of before used for the one pasted");
    }

    /// The size of the file cannot be asked for a moment (a server without the command, the
    /// connection down): the copy is not used then, but kept for when it can (audit E.6).
    #[test]
    fn open_copy_kept_when_the_size_cannot_be_asked() {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let op = Store::Dal(dal.clone());
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(64, 48).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let path = "dcim/open-copy-no-size.jpg";
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(dal.write(path, jpeg.clone())).unwrap();
        rt.block_on(crate::view_memory::read(&op, path, None, crate::view_memory::Use::View, false)).unwrap();
        rt.block_on(dal.delete(path)).unwrap();
        assert!(rt.block_on(crate::open_copy::kept(&op, path)).is_none(), "used without knowing the file");
        rt.block_on(dal.write(path, jpeg)).unwrap();
        assert!(rt.block_on(crate::open_copy::kept(&op, path)).is_some(), "the copy dropped when the size could not be asked");
    }

    /// A picture kept on this computer is not turned when the turn needs more than half of the
    /// memory, as one read from its source: the viewer asks first (audit E.6 b).
    #[test]
    fn viewer_save_of_the_open_copy_minds_the_memory() {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let op = Store::Dal(dal.clone());
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(1000, 1000).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        let ram = 4 << 20;
        for path in ["dcim/open-copy-large.png", "dcim/never-opened-large.png"] {
            rt.block_on(dal.write(path, png.clone())).unwrap();
        }
        let e = rt.block_on(turned_for(&op, "dcim/never-opened-large.png", (turn, None), false, ram)).unwrap_err();
        assert_eq!(e.0, TOO_LARGE, "read from its source");
        rt.block_on(crate::view_memory::read(&op, "dcim/open-copy-large.png", None, crate::view_memory::Use::View, true)).unwrap();
        let r = rt.block_on(turned_for(&op, "dcim/open-copy-large.png", (turn, None), false, ram));
        assert_eq!(r.err().map(|e| e.0), Some(TOO_LARGE), "from the copy kept on this computer");
    }

    /// A TIFF of several pages is not decoded, but read whole and written again: with the two over
    /// half of the memory Save asks, as for a picture too large (Extract and Remove refuse it),
    /// from the file, from its start alone and from the copy kept of it.
    #[test]
    fn tiff_turned_by_its_pages_minds_the_memory() {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let op = Store::Dal(dal.clone());
        let bytes = crate::tiff_file::tests::document(true);
        let size = bytes.len() as u64;
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        for path in ["made-up/scan.tif", "made-up/scan-open.jpg"] {
            rt.block_on(dal.write(path, bytes.clone())).unwrap();
        }
        rt.block_on(crate::view_memory::read(&op, "made-up/scan-open.jpg", None, crate::view_memory::Use::View, true)).unwrap();
        for path in ["made-up/scan.tif", "made-up/scan-open.jpg"] {
            for only in [None, Some(2)] {
                let r = |ram, anyway| rt.block_on(turned_for(&op, path, (turn, only), anyway, ram)).map(|r| r.1);
                assert_eq!(r(size * 4 - 1, false), Err((TOO_LARGE, (size * 2).to_string())), "{path}, {only:?}");
                assert_eq!(r(size * 4, false), Ok(false), "{path}, {only:?}: room enough");
                assert_eq!(r(0, true), Ok(false), "{path}, {only:?}: anyway");
            }
        }
        // By its start, without reading the rest.
        let head = |size, name| too_large_to_turn(&bytes[..64], size, name, turn, 1 << 30);
        assert_eq!(head(1 << 29, "scan.tif"), Some(1 << 30));
        assert_eq!(head(1 << 28, "scan.tif"), None);
        assert_eq!(head(1 << 29, "made-up.nef"), None, "a RAW photo, not turned at all");
    }

    /// The editor's overwrite: with a trash folder that cannot be made (a file has its name) the
    /// original stays as it was, under its name, and no hidden file is left; `replace` instead
    /// writes over it and leaves the original hidden. With a trash that works, the original goes
    /// there and the new image takes its name.
    #[test]
    fn overwrite_only_with_the_original_in_its_trash() {
        let dir = std::env::temp_dir().join(format!("eyecansee-keeping-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let blocked = dir.join("blocked");
        std::fs::create_dir_all(&blocked).unwrap();
        std::fs::write(blocked.join("a.jpg"), b"original").unwrap();
        std::fs::write(blocked.join(crate::trash::TRASH_DIR), b"a file, not a folder").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = |sub: &str| {
            let mut v: Vec<String> = std::fs::read_dir(dir.join(sub)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let e = rt.block_on(replace_keeping(&op, "blocked/a.jpg", b"new".to_vec(), Deletion::TrashFolder)).unwrap_err();
        assert_eq!(e.0, "error-trash-failed", "{e:?}");
        assert_eq!(std::fs::read(blocked.join("a.jpg")).unwrap(), b"original");
        assert_eq!(names("blocked"), [crate::trash::TRASH_DIR, "a.jpg"]);
        // `replace` goes on: the new image in place, the original left hidden.
        rt.block_on(replace(&op, "blocked/a.jpg", b"new".to_vec(), Deletion::TrashFolder)).unwrap();
        assert_eq!(std::fs::read(blocked.join("a.jpg")).unwrap(), b"new");
        assert!(names("blocked").iter().any(|n| n.ends_with(".eyecansee-old")), "{:?}", names("blocked"));
        // The next one too: the original left hidden, which that trash refuses again, is seen under a free name.
        rt.block_on(replace(&op, "blocked/a.jpg", b"newer".to_vec(), Deletion::TrashFolder)).unwrap();
        assert_eq!(std::fs::read(blocked.join("a.jpg")).unwrap(), b"newer");
        assert_eq!(std::fs::read(blocked.join("a (2).jpg")).unwrap(), b"original", "{:?}", names("blocked"));
        // A trash that can be made: the original goes there.
        std::fs::create_dir_all(dir.join("free")).unwrap();
        std::fs::write(dir.join("free/a.jpg"), b"original").unwrap();
        rt.block_on(replace_keeping(&op, "free/a.jpg", b"new".to_vec(), Deletion::TrashFolder)).unwrap();
        assert_eq!(std::fs::read(dir.join("free/a.jpg")).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join("free").join(crate::trash::TRASH_DIR).join("a.jpg")).unwrap(), b"original");
        assert_eq!(names("free"), [crate::trash::TRASH_DIR, "a.jpg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Issue #91: a paste over a file where the server refuses to rename onto a taken name (as
    /// FTP servers that refuse a rename over a file, and the local store here) puts the file aside
    /// under a name of its own: an original left by a save cut short, ".a.jpg.eyecansee-old", is
    /// never touched. A file a paste cut short had put aside, next to its image, goes as that
    /// paste would have done.
    #[test]
    fn paste_never_touches_a_saves_original() {
        let dir = std::env::temp_dir().join(format!("eyecansee-paste-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let (new, old) = source::save_names("a.jpg");
        std::fs::write(dir.join("a.jpg"), b"original").unwrap();
        std::fs::write(dir.join(&old), b"saved before").unwrap();
        for (round, aside_left, there) in [(1, false, &[".a.jpg.eyecansee-old", "a.jpg"][..]), (2, true, &[".a.jpg.eyecansee-old", "a (2).jpg", "a.jpg"])] {
            if aside_left {
                std::fs::write(dir.join(source::aside_name("a.jpg")), b"pasted over before").unwrap();
            }
            std::fs::write(dir.join(&new), format!("pasted {round}")).unwrap();
            rt.block_on(put_in_place(&op, &new, "a.jpg", &source::aside_name("a.jpg"))).unwrap();
            assert_eq!(std::fs::read_to_string(dir.join("a.jpg")).unwrap(), format!("pasted {round}"));
            assert_eq!(std::fs::read(dir.join(&old)).unwrap(), b"saved before", "round {round}");
            assert_eq!(names(), there, "round {round}");
        }
        assert_eq!(std::fs::read(dir.join("a (2).jpg")).unwrap(), b"pasted over before");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A write that fails halfway leaves nothing (#90): a new file is gone, a file it was replacing
    /// stays as it was, and no hidden file is left. The failure comes from the chunks (the reader
    /// stopped) and, on Linux, from the disk (`/dev/full` behind the name being written, as a full
    /// disk answers).
    #[test]
    fn failed_write_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("eyecansee-failed-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"original").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let broken = || {
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            tx.try_send(Ok(bytes::Bytes::from(vec![1u8; 4096]))).unwrap();
            tx.try_send(Err(std::io::Error::other("the reader stopped"))).unwrap();
            rx
        };
        for path in ["new.jpg", "a.jpg"] {
            for existed in [None, Some(path == "a.jpg")] {
                let e = rt.block_on(write_file(&op, path, 8192, broken(), existed)).unwrap_err();
                assert_eq!(e.1, "the reader stopped");
                assert_eq!(names(), ["a.jpg"], "{path} {existed:?}");
                assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), b"original");
            }
        }
        // A whole write over a file replaces it, nothing hidden left.
        rt.block_on(write_whole(&op, "a.jpg", b"second".to_vec())).unwrap();
        assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), b"second");
        assert_eq!(names(), ["a.jpg"]);
        #[cfg(target_os = "linux")]
        {
            let big = vec![7u8; 4 << 20];
            // A new file on a full disk.
            std::os::unix::fs::symlink("/dev/full", dir.join("full.jpg")).unwrap();
            let e = rt.block_on(op.write_chunks("full.jpg", big.len() as u64, whole(big.clone()))).unwrap_err();
            assert!(e.1.to_lowercase().contains("space"), "{e:?}");
            assert_eq!(names(), ["a.jpg"]);
            // Over a file: the new version, under its hidden name, does not fit.
            source::fat_names::steps::never(&dir, "new", libc::ENOSPC);
            rt.block_on(write_whole(&op, "a.jpg", big)).unwrap_err();
            assert_eq!(names(), ["a.jpg"]);
            assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), b"second");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 2.11 (#202): Save over a file whose original goes to the system trash, when the trash
    /// refuses it (here: the trash of this run's data folder cannot be made). The save fails and
    /// the original stays; the second name made for it goes too. Before, it was taken for the
    /// leftover of an older save and shown as "a (2).jpg", one more at every try. Linux only: the
    /// trash of the run is the one of `XDG_DATA_HOME`; on Windows the Recycle Bin is the computer's.
    #[cfg(target_os = "linux")]
    #[test]
    fn audit_2_11_trash_refused_leaves_a_copy() {
        if crate::audit_family_1::own_folder("replace::tests::audit_2_11_trash_refused_leaves_a_copy") {
            return;
        }
        let run = crate::audit_family_1::guard();
        let data = std::path::PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap());
        // The system trash of this run, never the user's: a file where its folder should be.
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("Trash"), b"not a folder").unwrap();
        let dir = run.join("two-eleven");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"original").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut tries = Vec::new();
        for _ in 0..2 {
            tries.push(rt.block_on(replace(&op, "a.jpg", b"new".to_vec(), Deletion::SystemTrash)));
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        eprintln!("saves: {tries:?}; folder: {names:?}; a.jpg: {:?}", std::fs::read_to_string(dir.join("a.jpg")));
        assert!(tries.iter().all(Result::is_err), "the trash was expected to refuse");
        assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), b"original", "the original stays");
        assert_eq!(names, ["a.jpg"], "copies of the original left in the folder");
    }

    /// Save after a turn (#177): a picture the turn decodes is not read for nothing when it needs
    /// more than half the RAM (`TOO_LARGE`, the memory as detail); a JPEG turned without
    /// re-encoding is turned whatever the RAM; an animated one is left to `SKIPPED`, not asked about.
    #[test]
    fn turned_only_when_it_fits_the_memory() {
        use crate::transform::{Op, Turn};
        let dir = std::env::temp_dir().join(format!("ecs-turn-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |format| {
            let mut v = Vec::new();
            image::DynamicImage::new_rgb8(64, 48).write_to(&mut std::io::Cursor::new(&mut v), format).unwrap();
            v
        };
        std::fs::write(dir.join("a.png"), file(image::ImageFormat::Png)).unwrap();
        std::fs::write(dir.join("a.jpg"), file(image::ImageFormat::Jpeg)).unwrap();
        std::fs::write(dir.join("b.png"), crate::encode::tests::apng(&file(image::ImageFormat::Png))).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let cw = Turn::default().then(Op::Cw);
        let (id, need) = rt.block_on(to_turn(&op, "a.png", cw, 0)).unwrap_err();
        assert!(id == TOO_LARGE && need.parse::<u64>().is_ok_and(|n| n > 0), "{id} {need}");
        assert!(rt.block_on(to_turn(&op, "a.png", cw, 1 << 40)).is_ok());
        assert!(rt.block_on(to_turn(&op, "a.jpg", cw, 0)).is_ok(), "without decoding");
        assert!(rt.block_on(to_turn(&op, "b.png", cw, 0)).is_ok(), "skipped after");
        assert_eq!(rt.block_on(turned(&op, "b.png", (cw, None), false)).unwrap_err().0, SKIPPED);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 8/12 R2.3: every save over an image of this computer takes its lock, so a listing in
    /// another window leaves its hidden files alone (`save_lock`, F8.1): Save of the editor and of
    /// the viewer (`replace_keeping`), a video turned (`replace_with_file`), a paste over a file
    /// (`write_replacing`, held while it writes and let go once done).
    #[test]
    fn audit_8_12_r2_3_saves_take_the_lock() {
        let root = std::env::temp_dir().join(format!("eyecansee-r2-3-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("r2-3")).unwrap();
        for n in ["a.jpg", "b.mp4", "c.jpg", "turned.mp4"] {
            std::fs::write(root.join("r2-3").join(n), b"old").unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let file = |n: &str| op.local_file(&format!("r2-3/{n}")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let before: Vec<bool> = ["a.jpg", "b.mp4", "c.jpg"].iter().map(|n| crate::save_lock::taken_once(&file(n))).collect();
        rt.block_on(replace_keeping(&op, "r2-3/a.jpg", b"new".to_vec(), Deletion::Permanent)).unwrap();
        rt.block_on(replace_with_file(&op, "r2-3/b.mp4", &root.join("r2-3/turned.mp4"), Deletion::Permanent, &Seen { stamp: None, sha: None })).unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let c = file("c.jpg");
        let while_writing = std::thread::scope(|s| {
            let c = c.clone();
            let told = s.spawn(move || {
                let wait = crate::test_wait::Wait::new();
                while !crate::save_lock::being_saved(&c) && !wait.over() {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let told = crate::save_lock::being_saved(&c);
                tx.blocking_send(Ok(bytes::Bytes::from_static(b"new"))).unwrap();
                told
            });
            rt.block_on(write_replacing(&op, "r2-3/c.jpg", 3, rx, Some(true), None, None)).unwrap();
            told.join().unwrap()
        });
        let after: Vec<bool> = ["a.jpg", "b.mp4", "c.jpg"].iter().map(|n| crate::save_lock::taken_once(&file(n))).collect();
        let held_after = crate::save_lock::being_saved(&c);
        let content = std::fs::read(&c).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((before, after), (vec![false; 3], vec![true; 3]), "lock taken (editor, video, paste)");
        assert!(while_writing, "the paste not told to the other windows while it writes");
        assert!(!held_after, "still told once done");
        assert_eq!(content, b"new");
    }

    /// A video turned and saved over itself on a phone that refuses the hidden name its new file
    /// is written under (24/12): said with the name of the video, not the hidden one, and the video
    /// stays as it was, with nothing left beside it. One of the longest name a phone holds is
    /// saved: its hidden name was one character too long for MTP. On mtp-rs's virtual phone, which
    /// refuses what the disks here do: a name of Windows, a folder that takes nothing elsewhere.
    #[test]
    fn a_video_saved_under_a_name_the_phone_refuses() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-turned-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dcim = root.join("phone/DCIM");
        std::fs::create_dir_all(&dcim).unwrap();
        let turned = root.join("turned.mp4");
        std::fs::write(&turned, b"made-up video, turned").unwrap();
        let (asked, long) = ("what?.mp4", format!("{}.mp4", "a".repeat(250)));
        for name in [asked, &long] {
            if cfg!(not(windows)) || name != asked {
                std::fs::write(dcim.join(name), b"made-up video").unwrap();
            }
        }
        // A made-up serial.
        let serial = format!("eyecansee-test-turned-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let save = |name: &str| rt.block_on(replace_with_file(&phone, &format!("Internal storage/DCIM/{name}"), &turned, Deletion::Permanent, &Seen { stamp: None, sha: None }));
        #[cfg(unix)]
        let takes = |mode| std::fs::set_permissions(&dcim, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        #[cfg(unix)]
        takes(0o555);
        let refused = save(asked);
        #[cfg(unix)]
        takes(0o755);
        let kept = std::fs::read(dcim.join(asked)).ok();
        let whole = save(&long);
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        let mut left: Vec<String> = std::fs::read_dir(&dcim).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let saved = std::fs::read(dcim.join(&long)).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(refused, Err((crate::mtp::NAME_REFUSED, asked.to_string())));
        assert_eq!((whole, saved), (Ok(()), b"made-up video, turned".to_vec()), "the longest name");
        if cfg!(windows) {
            assert_eq!(left, [long]);
        } else {
            assert_eq!((kept, left), (Some(b"made-up video".to_vec()), vec![long, asked.to_string()]));
        }
    }
}
