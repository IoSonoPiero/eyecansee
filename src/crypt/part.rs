//! A file or a folder being made: under a hidden name next to its place (`trash::part_name`), gone
//! when dropped (a failure, Cancel), and with its own name, never over another item, only when whole
//! (`publish`). Each is also written down in the cache folder, so that what a close by force or a
//! power cut leaves, which can be a file in clear, goes at the next start (`tidy`); so does one that
//! could not be removed when dropped, open in another program on Windows. An encrypted file
//! that is whole is written down with the name it is to have (`keep_as`): its originals may be gone,
//! and the next start gives it that name instead. With another disk at that path nothing there is
//! touched, and the note waits for its own (`disk::volume`).

use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::unfinished::{self, Remaining};
use super::Error;

pub(crate) struct Part {
    pub(super) path: PathBuf,
    note: Option<PathBuf>,
    /// The disk it is on (`disk_of`).
    disk: Option<String>,
    /// The note says that it is whole (`keep_as`).
    kept: bool,
    published: bool,
}

impl Part {
    /// A new empty file for `wanted`.
    pub(crate) fn file(wanted: &Path) -> Result<(Self, File), Error> {
        Self::file_like(wanted, None)
    }

    /// `file`, with the rights `like` of the one it is made from.
    pub(super) fn file_like(wanted: &Path, like: Option<&crate::replace::rights::Rights>) -> Result<(Self, File), Error> {
        Self::make(wanted, |path| crate::replace::rights::file(path, like))
    }

    /// A new empty folder for `wanted`; on a disk that is pulled out whole there before its name.
    pub(super) fn folder(wanted: &Path) -> Result<Self, Error> {
        use crate::source::fat_names::{goes, make_dir};
        let new = |path: &Path| {
            // One found there is another job's: `make_dir` alone would take it.
            std::fs::create_dir(path)?;
            if goes(path.parent().unwrap_or(path)) { make_dir(path).inspect_err(|_| _ = std::fs::remove_dir(path)) } else { Ok(()) }
        };
        Self::make(wanted, new).map(|(part, ())| part)
    }

    pub(super) fn make<T>(wanted: &Path, new: impl Fn(&Path) -> std::io::Result<T>) -> Result<(Self, T), Error> {
        for n in 0.. {
            let path = crate::trash::part_name(wanted, n);
            let disk = disk_of(&path);
            // Before it is made: cut short just after, it would have the name of the whole one.
            if gone(&path) && !forget_kept(&path, disk.as_deref()) {
                continue;
            }
            // Written down first: made and not written down, a crash would leave it for good.
            let note = note(&path, disk.as_deref());
            match new(&path) {
                Ok(made) => {
                    forget_older(&path, disk.as_deref(), note.as_deref());
                    return Ok((Self { path, note, disk, kept: false, published: false }, made));
                }
                Err(e) => {
                    forget(note.as_deref());
                    if e.kind() != ErrorKind::AlreadyExists {
                        return Err(Error::Write(e));
                    }
                }
            }
        }
        unreachable!()
    }

    /// Written down as whole, before the only copy can depend on it: from here on it is never
    /// removed by `tidy`, but given the name `wanted`, or the first free one after it. Without a
    /// note, or when its disk refuses, there is none, and `tidy` knows nothing of it.
    pub(super) fn keep_as(&mut self, wanted: &Path) -> Result<(), Error> {
        let Some(note) = &self.note else { return Ok(()) };
        let whole = std::path::absolute(wanted).ok().and_then(|w| w.to_str().map(|w| format!("\0{w}")));
        let written = |text: String| {
            use std::io::Write;
            let mut f = File::options().append(true).open(note)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()
        };
        if whole.is_none_or(|text| written(text).is_err()) {
            std::fs::remove_file(note).map_err(Error::Write)?;
            self.note = None;
        }
        // Its own folder too: a note that comes back as it was would have the file removed.
        folder_on_disk(&notes().unwrap_or_default()).map(|_| self.kept = true)
    }

    /// `wanted`, or the first free name after it, given to the file or folder, whole now; on the
    /// disk when this returns (Linux: the folder too, or a power cut could take the name away).
    pub(super) fn publish(mut self, wanted: &Path) -> Result<PathBuf, Error> {
        let to = rename(&self.path, wanted)?;
        // The hidden name is free again: another window may have taken it already.
        self.published = true;
        // Not known to be on the disk, or its folder failed when asked, which takes nothing from a file
        // that has its name: the note of a file to keep stays until the next start, when the hidden
        // name may be back.
        let on_disk = folder_on_disk(to.parent().unwrap_or(Path::new(""))).unwrap_or_else(|e| {
            log!("crypt: {to:?} has its name, not known to be on the disk: {e:?}");
            false
        });
        if !on_disk && self.kept {
            self.note = None;
        }
        Ok(to)
    }

    /// `to`, a file made here, replaced by this one, whole now (`mp4::tags`): until then `to` stays
    /// as it is.
    pub(crate) fn replace(mut self, to: &Path) -> std::io::Result<()> {
        crate::source::rename_patient(&self.path, to)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        // Still there, or on a disk that is not there now: its note too, for the next start.
        if self.published || (!another_disk(&self.path, self.disk.as_deref()) && remove(&self.path)) {
            forget(self.note.as_deref());
        }
    }
}

/// `from` given the name `wanted`, or the first free one after it.
pub(super) fn rename(from: &Path, wanted: &Path) -> Result<PathBuf, Error> {
    let own = wanted.file_name().unwrap_or_default().to_string_lossy();
    let mut to = wanted.to_path_buf();
    loop {
        match crate::source::rename_free(from, &to) {
            Ok(()) => return Ok(to),
            // Free when looked at, and taken since: looked for again.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => to = wanted.with_file_name(free_name(&own, |n| wanted.with_file_name(n).symlink_metadata().is_ok())),
            Err(e) => return Err(Error::Write(e)),
        }
    }
}

/// The first free name after `name`; the number goes before all the endings of an encrypted file,
/// "photo (2).jpg.age", so that decrypting it gives a name with its own ending.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    match super::strip(name, super::AGE) {
        Some(inner) => {
            let end = &name[inner.len()..];
            let whole = |n: usize| crate::trash::numbered(inner, n, |new| crate::trash::Count::HERE.fits(name, &format!("{new}{end}"))) + end;
            std::iter::once(name.to_string()).chain((2..).map(whole)).find(|n| !taken(n)).unwrap_or_default()
        }
        None => crate::trash::free_name_by(crate::trash::Count::HERE, taken, name),
    }
}

/// `source::folder_on_disk`, for the names given here.
pub(super) fn folder_on_disk(dir: &Path) -> Result<bool, Error> {
    #[cfg(test)]
    step("folder on the disk", dir);
    #[cfg(test)]
    if NOT_SURE.get() {
        return Ok(false);
    }
    #[cfg(test)]
    if FAILS.with_borrow(|f| f.as_deref() == Some(dir)) {
        return Err(Error::Write(std::io::Error::other("made up")));
    }
    crate::source::folder_on_disk(dir).map_err(Error::Write)
}

/// The system's error in one of `folder_on_disk`.
pub(super) fn system(e: Error) -> std::io::Error {
    match e {
        Error::Write(e) => e,
        e => std::io::Error::other(format!("{e:?}")),
    }
}

/// Tests: `what` was done to `path`.
#[cfg(test)]
pub(super) fn step(what: &'static str, path: &Path) {
    STEPS.with_borrow_mut(|s| s.push((what, path.into())));
}

#[cfg(test)]
thread_local! {
    /// What was done on this thread, in order (`step`).
    pub(super) static STEPS: std::cell::RefCell<Vec<(&'static str, PathBuf)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The disk is one that cannot write the names of a folder when asked (`folder_on_disk`).
    pub(super) static NOT_SURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A note of a whole file cannot be removed, as one another program has open on Windows (`forget_kept`).
    pub(super) static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The folder that fails when asked.
    pub(super) static FAILS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Removes what is at `path`, a hidden name of ours: a folder with all it holds, no link followed.
/// Whether it is gone (`gone`).
fn remove(path: &Path) -> bool {
    let removed = match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => crate::source::fat_names::remove(path),
        Err(e) => Err(e),
    };
    // Looked at again, whatever was answered: Windows can say yes and wait for who has it open.
    let gone = gone(path);
    if !gone {
        log!("crypt: {path:?} left: {removed:?}");
    }
    gone
}

/// Whether nothing is at `path` for sure: not so when its disk is not connected now, or does not say.
pub(super) fn gone(path: &Path) -> bool {
    std::path::absolute(path).is_ok_and(|p| p.parent().is_some_and(Path::is_dir)) && path.symlink_metadata().is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

pub(super) fn notes() -> Option<PathBuf> {
    Some(crate::thumbcache::cache_dir()?.join("crypt"))
}

/// Before what tells the disk in a note: the name of a file to keep, which can follow, is a whole path.
const DISK: &str = "disk ";

/// What tells in a note the disk of the hidden name `path`, not which one it is; `None`: not known.
fn disk_of(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    unfinished::disk_print(path.to_str()?, path.parent()?)
}

/// Whether the disk at `path` now is, for sure, not `own` (`disk_of`).
fn another_disk(path: &Path, own: Option<&str>) -> bool {
    own.is_some_and(|own| disk_of(path).is_some_and(|now| now != own))
}

/// Writes down that `path` is about to be made on `disk`: the file that says it. Without it the job
/// goes on.
fn note(path: &Path, disk: Option<&str>) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;
    let disk = disk.map(|disk| format!("\0{DISK}{disk}")).unwrap_or_default();
    new_note(&notes()?, "", &format!("{}{disk}", path.to_str()?), false).ok()
}

/// A new file in the folder `dir` that says `text`, its name with the ending `end`; `on_disk`: there, and with
/// its name, when this returns. An error: there is none.
pub(super) fn new_note(dir: &Path, end: &str, text: &str, on_disk: bool) -> std::io::Result<PathBuf> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    // Never a name given before: `forget` of a `Part` whose note is gone would remove another's.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(dir)?;
    loop {
        let note = dir.join(format!("{}-{}", crate::other_windows::id(), NEXT.fetch_add(1, Ordering::Relaxed))).with_extension(end);
        match crate::temp_file::new_private(&note) {
            Ok(mut f) => {
                let written = f.write_all(text.as_bytes()).and_then(|()| if on_disk { f.sync_all() } else { Ok(()) });
                drop(f);
                let there = written.and_then(|()| if on_disk { folder_on_disk(dir).map(drop).map_err(system) } else { Ok(()) });
                return there.inspect_err(|_| forget(Some(&note))).map(|()| note.clone());
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// `note` says `text` from now on, whole at any moment; refused, what it said.
pub(super) fn note_again(note: &Path, text: &str) {
    use std::io::Write;
    // Not a name of a note of originals: left there, a start takes it away.
    let new = note.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let written = crate::temp_file::new_private(&new).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|()| crate::source::rename_patient(&new, note)) {
        log!("crypt: {note:?} not written again: {e}");
        forget(Some(&new));
    }
}

pub(super) fn forget(note: Option<&Path>) {
    if let Some(note) = note {
        let _ = std::fs::remove_file(note);
    }
}

/// The other notes of `path`, just made anew on `disk`, but for those of another disk: what they say of
/// it is of a file that had that name before.
fn forget_older(path: &Path, disk: Option<&str>, own: Option<&Path>) {
    for (note, _) in notes_of(path, disk).iter().filter(|(note, _)| Some(note.as_path()) != own) {
        forget(Some(note));
    }
}

/// The notes of whole files (`keep_as`) that were at `path` on `disk`, where nothing is now: each has its
/// name, but stays written down where the disk does not say so (`publish`), as on Windows. Whether they
/// are all gone.
fn forget_kept(path: &Path, disk: Option<&str>) -> bool {
    notes_of(path, disk).iter().filter(|(_, said)| said.keep.is_some()).all(|(note, _)| {
        #[cfg(test)]
        if HELD.get() {
            return false;
        }
        std::fs::remove_file(note).is_ok() || note.symlink_metadata().is_err_and(|e| e.kind() == ErrorKind::NotFound)
    })
}

/// The notes of `path`, but for those of a disk that is not `disk`.
fn notes_of(path: &Path, disk: Option<&str>) -> Vec<(PathBuf, Said)> {
    let Some(entries) = notes().and_then(|dir| std::fs::read_dir(dir).ok()) else { return Vec::new() };
    let Ok(path) = std::path::absolute(path) else { return Vec::new() };
    let said = entries.flatten().filter_map(|e| Some((e.path(), read(&e.path())?)));
    said.filter(|(_, said)| said.path == path && (said.disk.is_none() || disk.is_none() || said.disk.as_deref() == disk)).collect()
}

/// What a note says.
struct Said {
    /// The hidden name.
    path: PathBuf,
    /// Its disk (`disk_of`); `None`: not known.
    disk: Option<String>,
    /// The name of a file to keep (`keep_as`).
    keep: Option<PathBuf>,
}

/// What `note` says; not one of originals.
fn read(note: &Path) -> Option<Said> {
    if unfinished::is_note(note) {
        return None;
    }
    let text = std::fs::read_to_string(note).ok()?;
    let mut said = Said { path: PathBuf::new(), disk: None, keep: None };
    for (n, part) in text.split('\0').enumerate() {
        match part.strip_prefix(DISK) {
            _ if n == 0 => said.path = part.into(),
            // Of a note cut short while it was written, neither is known.
            Some(disk) => said.disk = Some(disk.to_string()).filter(|d| d.len() == 64),
            None => said.keep = Some(PathBuf::from(part)).filter(|keep| keep.is_absolute()),
        }
    }
    Some(said)
}

/// A note as the start found it, and what it says.
type Found = (PathBuf, Option<Said>);

/// The work of `tidy`, until the window waits for its end (`tidying`).
static TIDYING: Mutex<Option<Tidying>> = Mutex::new(None);
/// At its end, the originals to ask about.
type Tidying = std::thread::JoinHandle<Vec<Remaining>>;

/// At the start of a window alone (`temp_file::remove_old_copies`): what a job cut short left goes.
pub(crate) fn tidy() {
    let folders: Vec<PathBuf> = [notes(), unfinished::folder()].into_iter().flatten().collect();
    *TIDYING.lock().unwrap() = tidy_away(&folders);
}

/// The work of `tidy` under way, once; `None`: there was nothing to do.
pub(crate) fn tidying() -> Option<Tidying> {
    TIDYING.lock().unwrap().take()
}

/// The notes there are now in `folders`, listed before this returns and followed on a
/// thread of their own: the window does not wait for a share that does not answer. Those of the jobs
/// begun meanwhile are not in the list.
// ponytail: one thread for all of them: a share that never answers keeps the notes after it for
// another start. One thread for each folder, if that is ever seen.
pub(super) fn tidy_away(folders: &[PathBuf]) -> Option<Tidying> {
    let (originals, parts): (Vec<PathBuf>, Vec<PathBuf>) = folders.iter().filter_map(|dir| std::fs::read_dir(dir).ok()).flatten().flatten().map(|e| e.path()).partition(|n| unfinished::is_note(n));
    let found: Vec<Found> = parts.into_iter().map(|note| { let said = read(&note); (note, said) }).collect();
    (!originals.is_empty() || !found.is_empty()).then(|| {
        crate::logging::spawn_named("crypt-tidy", move || {
            // First, an encrypted file that has to have its name back: the originals ask for it.
            follow(found);
            let mut left = Vec::new();
            originals.iter().for_each(|note| unfinished::finish(note, &mut left));
            left
        })
    })
}

fn follow(mut found: Vec<Found>) {
    while let Some((note, said)) = found.pop() {
        // Only a name this file gives: whatever else a note says is not touched.
        if let Some(said) = said
            && said.path.is_absolute()
            && said.path.file_name().is_some_and(|n| crate::trash::is_part(&n.to_string_lossy()))
            && !followed(&note, &said, &found)
        {
            continue;
        }
        forget(Some(&note));
    }
}

/// What `note` says, `said`, done; `false`: at another start. `old`: the other notes found.
fn followed(note: &Path, said: &Said, old: &[Found]) -> bool {
    let path = said.path.as_path();
    // Its disk not connected now, or another one in its place.
    if !folder_there(path) || another_disk(path, said.disk.as_deref()) {
        return false;
    }
    // Removed already, or, for one to keep, it has its name.
    if gone(path) {
        return true;
    }
    // Looked at after the file, in this order: a job begun since, in this window or in another, writes
    // its note before it makes the file (`Part::make`), and cannot make it while an old one is there.
    if made_since(note, path, old) {
        return false;
    }
    match &said.keep {
        // Whole, its originals perhaps destroyed: never removed.
        Some(keep) => named_at_last(path, keep),
        None => {
            let removed = remove(path);
            if removed {
                log!("crypt: {path:?}, left by a job cut short, removed");
            }
            removed
        }
    }
}

/// Whether the folder of `path` answers, and is one.
pub(super) fn folder_there(path: &Path) -> bool {
    #[cfg(test)]
    while path.parent().is_some_and(|dir| SILENT.lock().unwrap().iter().any(|s| s == dir)) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    path.parent().is_some_and(Path::is_dir)
}

/// The folders that do not answer, made up by a test, until they are taken out.
#[cfg(test)]
pub(super) static SILENT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether a job begun after `note` and `old` were listed has a note of the hidden name `path`.
fn made_since(note: &Path, path: &Path, old: &[Found]) -> bool {
    let Some(entries) = note.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else { return false };
    entries.flatten().map(|e| e.path()).filter(|n| n != note && !old.iter().any(|(o, _)| o == n)).any(|n| read(&n).is_some_and(|said| said.path == path))
}

/// The encrypted file still at the hidden name `path` given its own; `false`: at another start.
fn named_at_last(path: &Path, own: &Path) -> bool {
    // Never out of the folder it is in, whatever the note says.
    let wanted = path.with_file_name(own.file_name().unwrap_or(path.as_os_str()));
    match rename(path, &wanted).and_then(|to| folder_on_disk(to.parent().unwrap_or(Path::new(""))).map(|_| to)) {
        Ok(to) => {
            log!("crypt: {path:?}, encrypted whole by a job cut short, is now {to:?}");
            true
        }
        Err(e) => {
            log!("crypt: {path:?}, encrypted whole by a job cut short, not given its name: {e:?}");
            false
        }
    }
}
