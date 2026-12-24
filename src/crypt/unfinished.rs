//! The originals whose deletion was cut short. Each is given a name that says nothing and then
//! deleted (`originals::delete`): a program closed by force or a power cut between the two leaves it
//! in its folder, in clear where the disk does not write over it. Before the first of a job has that
//! name they are all written down in the cache folder, on the disk; the note goes with the last one
//! deleted, and what is left of it is followed at the next start, away from the window (`part::tidy`).
//!
//! The next start asks nobody, so it deletes only when nothing is in doubt: the note is one of ours,
//! and whole; the file is the one written down, by its size and by what tells it from any other on
//! its disk; and the encrypted file is there, and whole. If one of these is missing the file stays as
//! it is, the log says why, and the note waits for another start.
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
use super::{disk, originals, part};

/// How a note begins and ends: one cut short while it was written has no end.
const START: &str = "EyeCanSee originals 1";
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
}

struct Note {
    /// The encrypted file, how long it is, and its SHA-256.
    sealed: PathBuf,
    len: u64,
    print: Print,
    files: Vec<One>,
}

/// Writes down that `files`, each with the hidden name it is to have, are about to be deleted, being
/// in the encrypted file of `checked`: the note, on the disk when this returns. Without it the job
/// goes on, as without those of `part`.
pub(super) fn write<'a>(checked: &Checked, files: impl Iterator<Item = (&'a Original, &'a Path)>) -> Option<PathBuf> {
    let (sealed, len, print) = checked.whole()?;
    let files = files
        .filter_map(|(one, hidden)| {
            let id = list::open(&one.path).ok().and_then(|(file, _)| disk::lasting(&file));
            Some(One { path: std::path::absolute(hidden).ok()?, len: one.stamp.len, id })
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
                Some(format!("{}\0{}\0{id}\0", one.path.to_str()?, one.len))
            })
            .collect();
        Some(format!("{START}\0{}\0{}\0{}\0{}\0{}{END}", self.sealed.to_str()?, self.len, self.print, files.len(), files.concat()))
    }

    /// `None`: not a whole note of ours.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('\0');
        let mut next = || parts.next();
        if next()? != START {
            return None;
        }
        let (sealed, len, print) = (PathBuf::from(next()?), next()?.parse().ok()?, next()?.to_string());
        let count: usize = next()?.parse().ok()?;
        let mut files = Vec::new();
        for _ in 0..count {
            let (path, len) = (PathBuf::from(next()?), next()?.parse().ok()?);
            let id = match next()? {
                "" => None,
                id => id.split_once('-').and_then(|(disk, number)| Some((disk.parse().ok()?, number.parse().ok()?))),
            };
            // Only a name that `originals` gives.
            if !path.is_absolute() || !originals::is_hidden(path.file_name()?.to_str()?) {
                return None;
            }
            files.push(One { path, len, id });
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

/// At a start, away from the window: the originals of `note` still under their hidden names deleted.
/// Whether the note can go: nothing of it is left, or it is not one of ours.
pub(super) fn finish(note: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(note) else { return false };
    let Some(said) = Note::read(&text) else {
        // Cut short while it was written: no original had another name yet.
        log!("crypt: {note:?} is not a whole note of originals: nothing deleted");
        return true;
    };
    // Read whole only when there is something to delete, and once.
    let mut sealed = None;
    let mut done = true;
    for one in &said.files {
        // Its disk not connected now: at another start.
        if !part::folder_there(&one.path) {
            done = false;
        } else if !part::gone(&one.path) {
            match one.delete(|| sealed.get_or_insert_with(|| said.sealed_now()).clone().map(|stamp| (said.sealed.clone(), stamp))) {
                Ok(()) => log!("crypt: {:?}, an original whose deletion was cut short, deleted", one.path),
                Err(why) => {
                    log!("crypt: {:?}, an original whose deletion was cut short, left as it is: {why}", one.path);
                    done = false;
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
}
