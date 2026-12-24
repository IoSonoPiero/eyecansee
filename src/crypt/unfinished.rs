//! The originals whose deletion was cut short. Each is given a name that says nothing and then
//! deleted (`originals::delete`): a program closed by force or a power cut between the two leaves it
//! in its folder, in clear where the disk does not write over it. Before the first of a job has that
//! name they are all written down in the cache folder, on the disk; the note goes with the last one
//! deleted, and what is left of it is followed at the next start, away from the window (`part::tidy`).
//!
//! The next start asks nobody, so it deletes only when nothing is in doubt: the note is one of ours,
//! and whole; the file is the one written down, by its size and by what tells it from any other on
//! its disk; and the encrypted file is there, and whole. If one of these is missing the file stays as
//! it is, the log says why, and the note waits for another start. Of one that can still be read the
//! user is told, and asked (`Remaining`, `crypt_left`): not of one already written over, which holds
//! nothing any more.
//!
//! Whole, without the password: as long as it was, and with the SHA-256 of the bytes written when it
//! was made. Those are the bytes that `verify` then read again from the disk, decrypted, and found as
//! the originals: if they are all there, so is what they hold.
//!
//! The note has no password, no content, and not the name that an original had.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ring::digest::{Context, SHA256};

use super::list::{self, Original, Stamp};
use super::verify::Checked;
use super::{Left, disk, originals, part};

/// How a note begins and ends: one cut short while it was written has no end.
const START: &str = "EyeCanSee originals 2";
/// How one began that did not say which files are written over (`One::over`).
const START_1: &str = "EyeCanSee originals 1";
/// What a note says of a file written over.
const OVER: &str = "over";
const END: &str = "end";
/// The ending of the name of a note, among those of `part`.
const NOTE: &str = "originals";

/// SHA-256, in hexadecimal.
pub(super) type Print = String;

/// What goes through to `inner`, and its SHA-256.
pub(super) struct Printed<W> {
    inner: W,
    sum: Context,
}

impl<W> Printed<W> {
    pub(super) fn new(inner: W) -> Self {
        Self { inner, sum: Context::new(&SHA256) }
    }

    pub(super) fn end(self) -> (W, Print) {
        (self.inner, hex(self.sum))
    }
}

impl<W: Write> Write for Printed<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.sum.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn hex(sum: Context) -> Print {
    sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// An original about to be given the hidden name `path`.
struct One {
    path: PathBuf,
    len: u64,
    /// `disk::lasting`; `None`: its disk has nothing that tells it, and it is never deleted here.
    id: Option<(u64, u64)>,
    /// Written over before it has the hidden name: with that name, nothing of it can be read.
    over: bool,
}

/// Whether writing over the file open as `file` leaves nothing of it, on a disk where that helps.
fn in_place(file: &File) -> bool {
    disk::names(file).is_ok_and(|n| n == 1) && !disk::elsewhere(file)
}

/// An original that a start did not delete, still there and still readable: for the user to decide.
#[derive(Clone, Debug)]
pub(crate) struct Remaining {
    pub(crate) path: PathBuf,
    pub(crate) len: u64,
    note: PathBuf,
    /// As it was found; `None`: it could not be opened then.
    stamp: Option<Stamp>,
    /// The encrypted file, as it was found whole. `None`: it was not, and this may be the only copy.
    sealed: Option<(PathBuf, Stamp)>,
}

struct Note {
    /// The encrypted file, how long it is, and its SHA-256.
    sealed: PathBuf,
    len: u64,
    print: Print,
    files: Vec<One>,
}

/// Writes down that `files`, each with the hidden name it is to have and whether its disk is one
/// where writing over it helps, are about to be deleted, being in the encrypted file of `checked`: the note, on the disk when this returns. Without it the job
/// goes on, as without those of `part`.
pub(super) fn write<'a>(checked: &Checked, files: impl Iterator<Item = (&'a Original, &'a Path, bool)>) -> Option<PathBuf> {
    let (sealed, len, print) = checked.whole()?;
    let files = files
        .filter_map(|(one, hidden, over)| {
            let file = list::open(&one.path).ok().map(|(file, _)| file);
            let over = over && file.as_ref().is_some_and(in_place);
            Some(One { path: std::path::absolute(hidden).ok()?, len: one.stamp.len, id: file.as_ref().and_then(disk::lasting), over })
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        return None;
    }
    let text = Note { sealed: std::path::absolute(sealed).ok()?, len, print: print.into(), files }.text()?;
    let note = part::new_note(NOTE, &text, true);
    if note.is_none() {
        log!("crypt: the originals about to be deleted not written down");
    }
    note
}

/// Whether `note` is one of these, by its name.
pub(super) fn is_note(note: &Path) -> bool {
    note.extension().is_some_and(|e| e == NOTE)
}

impl Note {
    /// `None`: the path of the encrypted file is not text. An original whose path is not is left out.
    fn text(&self) -> Option<String> {
        let files: Vec<String> = self
            .files
            .iter()
            .filter_map(|one| {
                let id = one.id.map(|(disk, number)| format!("{disk}-{number}")).unwrap_or_default();
                Some(format!("{}\0{}\0{id}\0{}\0", one.path.to_str()?, one.len, if one.over { OVER } else { "" }))
            })
            .collect();
        Some(format!("{START}\0{}\0{}\0{}\0{}\0{}{END}", self.sealed.to_str()?, self.len, self.print, files.len(), files.concat()))
    }

    /// `None`: not a whole note of ours.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('\0');
        let mut next = || parts.next();
        let says_over = match next()? {
            START => true,
            START_1 => false,
            _ => return None,
        };
        let (sealed, len, print) = (PathBuf::from(next()?), next()?.parse().ok()?, next()?.to_string());
        let count: usize = next()?.parse().ok()?;
        let mut files = Vec::new();
        for _ in 0..count {
            let (path, len) = (PathBuf::from(next()?), next()?.parse().ok()?);
            let id = match next()? {
                "" => None,
                id => id.split_once('-').and_then(|(disk, number)| Some((disk.parse().ok()?, number.parse().ok()?))),
            };
            let over = says_over && next()? == OVER;
            // Only a name that `originals` gives.
            if !path.is_absolute() || !originals::is_hidden(path.file_name()?.to_str()?) {
                return None;
            }
            files.push(One { path, len, id, over });
        }
        (next()? == END && next().is_none() && sealed.is_absolute()).then_some(Self { sealed, len, print, files })
    }

    /// The encrypted file, as it is on the disk now, if it is whole.
    fn sealed_now(&self) -> Result<Stamp, String> {
        let (mut file, stamp) = list::open(&self.sealed).map_err(|e| format!("the encrypted file {:?} cannot be read: {e}", self.sealed))?;
        let changed = || format!("the encrypted file {:?} is not as it was", self.sealed);
        if stamp.len != self.len {
            return Err(changed());
        }
        let mut sum = Context::new(&SHA256);
        let mut buf = vec![0; 1 << 20];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => sum.update(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(format!("the encrypted file {:?} cannot be read: {e}", self.sealed)),
            }
        }
        if hex(sum) == self.print && Stamp::of(&file).is_ok_and(|now| now == stamp) { Ok(stamp) } else { Err(changed()) }
    }
}

/// At a start, away from the window: the originals of `note` still under their hidden names deleted,
/// and those to ask about added to `left`. Whether the note can go: nothing of it is left, or it is
/// not one of ours.
pub(super) fn finish(note: &Path, left: &mut Vec<Remaining>) -> bool {
    let Ok(text) = std::fs::read_to_string(note) else { return false };
    let Some(said) = Note::read(&text) else {
        // Cut short while it was written: no original had another name yet.
        log!("crypt: {note:?} is not a whole note of originals: nothing deleted");
        return true;
    };
    // Read whole only when there is something to delete or to ask, and once.
    let mut read = None;
    let mut sealed = || read.get_or_insert_with(|| said.sealed_now()).clone().map(|stamp| (said.sealed.clone(), stamp));
    let mut done = true;
    for one in &said.files {
        // Its disk not connected now: at another start.
        if !part::folder_there(&one.path) {
            done = false;
        } else if !part::gone(&one.path) {
            match one.delete(&mut sealed) {
                Ok(()) => log!("crypt: {:?}, an original whose deletion was cut short, deleted", one.path),
                Err(why) => {
                    log!("crypt: {:?}, an original whose deletion was cut short, left as it is: {why}", one.path);
                    done = false;
                    left.extend(one.remaining(note, &mut sealed));
                }
            }
        }
    }
    done
}

impl One {
    /// Deleted, if it is the file written down and the encrypted one, `sealed`, is whole.
    fn delete(&self, sealed: impl FnOnce() -> Result<(PathBuf, Stamp), String>) -> Result<(), String> {
        let (file, stamp): (File, Stamp) = list::open_as(&self.path, &mut originals::to_destroy(false)).map_err(|e| e.to_string())?;
        if stamp.len != self.len {
            return Err("its size is another".into());
        }
        if self.id.is_none() || disk::lasting(&file) != self.id {
            return Err("not known to be the same file".into());
        }
        let (path, whole) = sealed()?;
        // Looked at again for each: it can go while the others are deleted.
        if !list::open(&path).is_ok_and(|(_, now)| now == whole) {
            return Err(format!("the encrypted file {path:?} is not as it was"));
        }
        originals::remove(&self.path, &file).map_err(|left| format!("{left:?}"))
    }

    /// What to ask about it, not deleted; `None`, and the log says why: it holds nothing any more, or
    /// it is not the file written down.
    fn remaining(&self, note: &Path, sealed: impl FnOnce() -> Result<(PathBuf, Stamp), String>) -> Option<Remaining> {
        let no = |why: &str| {
            log!("crypt: {:?} not asked about: {why}", self.path);
            None
        };
        // Itself, not what a link leads to.
        if !self.path.symlink_metadata().is_ok_and(|meta| meta.is_file() && meta.len() == self.len) {
            return no("another item, or another size");
        }
        // It may be open in another program now.
        let file = list::open(&self.path).ok();
        // The number of a disk can change (`disk::lasting`), not that of a file on it.
        if let (Some((disk, number)), Some((now, n))) = (self.id, file.as_ref().and_then(|(file, _)| disk::lasting(file)))
            && disk == now
            && number != n
        {
            return no("another file");
        }
        // A file with another name since is still read under that one.
        if self.over && file.as_ref().is_none_or(|(file, _)| in_place(file)) {
            return no("written over already");
        }
        let sealed = sealed().map_err(|why| log!("crypt: {:?} may be the only copy: {why}", self.path)).ok();
        Some(Remaining { path: self.path.clone(), len: self.len, note: note.into(), stamp: file.map(|(_, stamp)| stamp), sealed })
    }
}

impl Remaining {
    /// Its encrypted file was not found, or not whole: this may be the only copy.
    pub(crate) fn alone(&self) -> bool {
        self.sealed.is_none()
    }

    /// Deleted for good, as the user asked, if it is still the file asked about, and its encrypted
    /// file, when there was one, is as it was; then its note, if nothing else of it is left.
    pub(crate) fn delete(&self) -> Result<(), Left> {
        if !part::gone(&self.path) {
            let (file, stamp) = list::open_as(&self.path, &mut originals::to_destroy(false)).map_err(|e| Left::Refused(e.to_string()))?;
            if stamp.len != self.len || self.stamp.as_ref().is_some_and(|found| *found != stamp) {
                return Err(Left::Changed);
            }
            if let Some((path, whole)) = &self.sealed
                && !list::open(path).is_ok_and(|(_, now)| now == *whole)
            {
                return Err(Left::NoCopy);
            }
            originals::remove(&self.path, &file)?;
            drop(file);
            log!("crypt: {:?}, an original whose deletion was cut short, deleted as asked", self.path);
            let _ = part::folder_on_disk(self.path.parent().unwrap_or(Path::new("")));
        }
        let said = std::fs::read_to_string(&self.note).ok().and_then(|text| Note::read(&text));
        if said.is_some_and(|said| said.files.iter().all(|one| part::gone(&one.path))) {
            part::forget(Some(&self.note));
        }
        Ok(())
    }
}
