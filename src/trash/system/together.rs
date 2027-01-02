//! Many files of one folder of a FAT or exFAT disk that is pulled out sent to its trash together (D467, 28/12/2026).
//! Each goes as `copied` sends it, in the same order, but the disk is written once for all of them after each step: one
//! file at a time 200 photos of 200 KB were 200 times as many forced writes, and on a disk mounted with `flush` 400
//! files closed, each waited for 100 ms.
//!
//! No file goes before all the copies and their notes are on the disk. A stick pulled out before that has every
//! file in its place, and at most hidden copies, notes with no file, and whole copies in the trash; the first two go
//! when the folder is opened (`left`). A file that fails is left out, and the others go on.

use std::fs::{File, Metadata};
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::copied::{Copy, name_free, removed};
use super::fat::{bin_of, make, mark_to_copy, not_here, parent, seen};
use super::linux::opened;
use crate::source::fat_names::{hidden_in, names_on_disk, room, shared_with, table_first, written};
use crate::source::folder_on_disk;

/// A file on its way.
struct One<'a> {
    /// Which of the items it is.
    n: usize,
    item: PathBuf,
    /// Open until its name is off the disk: only then its clusters are given back (`names_on_disk`).
    file: File,
    was: Metadata,
    /// What its note says.
    place: PathBuf,
    copy: Copy<'a>,
    /// The copy or the note, written and not yet closed, and its path.
    open: Option<(File, PathBuf)>,
    /// The name taken in the trash.
    held: PathBuf,
}

type Failed<'a> = Vec<(One<'a>, Error)>;

/// `items` sent to the trash of their disk, the mount table read once for them all. By item, as `fat::send`: `None`, it is as
/// it was, to be sent by itself.
pub(super) fn send(items: &[PathBuf]) -> Vec<Option<Result<()>>> {
    crate::mounts::once(|| sent_together(items))
}

fn sent_together(items: &[PathBuf]) -> Vec<Option<Result<()>>> {
    let mut sent: Vec<Option<Result<()>>> = items.iter().map(|_| None).collect();
    let first = |item: &PathBuf| {
        let file = opened(item)?;
        let (item, _) = seen(item, &file)?;
        let (bin, _) = bin_of(&item)?;
        Some((make(&file, &item, &bin), bin))
    };
    let Some((made, bin)) = items.first().and_then(first) else { return sent };
    if let Err(e) = made {
        log!("{} files not sent to {bin:?} together: {e}", items.len());
        return sent;
    }
    // Of one folder, read once for them all.
    let hidden = items.first().map(|item| hidden_in(parent(item))).unwrap_or_default();
    let mut all = Vec::new();
    for (n, item) in items.iter().enumerate() {
        match One::of(n, item, &bin, &hidden) {
            Some(Ok(one)) => all.push(one),
            Some(Err(e)) => sent[n] = not_here(item, &bin, e),
            None => {}
        }
    }
    let mut failed = Vec::new();
    if let Err(e) = in_trash(&bin, &mut all, &mut failed) {
        failed.extend(all.drain(..).map(|one| (one, again(&e))));
    }
    each(&mut all, &mut failed, |one| removed(&one.file, &one.item, &one.was));
    if let Some(one) = all.first() {
        let off = names_on_disk(parent(&one.item));
        all.iter().for_each(|one| sent[one.n] = Some(off.as_ref().map(drop).map_err(again)));
    }
    // Their clusters are given back here.
    drop(all);
    for (one, e) in failed {
        sent[one.n] = one.copy.given_up(&one.item, e);
    }
    sent
}

/// The files of `all` copied to the trash `bin`, each whole under its name there with its note, on the disk. Those that
/// cannot be go to `failed`. An error: of the disk, for all.
fn in_trash<'a>(bin: &Path, all: &mut Vec<One<'a>>, failed: &mut Failed<'a>) -> Result<()> {
    let (files, info) = (bin.join("files"), bin.join("info"));
    // The hidden names, still empty: a folder that has grown for them is written before the table says so, or the
    // disk would have there what was in those clusters before.
    folder_on_disk(bin)?;
    each(all, failed, One::poured);
    table_first(&files)?;
    on_disk(bin, all, failed)?;
    each(all, failed, One::noted);
    // The same for the notes; the table with it.
    folder_on_disk(&info)?;
    on_disk(&info, all, failed)?;
    room(&files, all.iter().map(|one| one.held.as_path()))?;
    each(all, failed, One::named);
    // The hidden names go from the disk before the others are written: never two of the same bytes.
    folder_on_disk(bin)?;
    names_on_disk(&files)?;
    each(all, failed, One::whole);
    Ok(())
}

/// What the files of `all` have open written to the disk, all at once, and closed. Each is asked for after that: it is
/// on the disk already, and an error is its own.
fn on_disk<'a>(dir: &Path, all: &mut Vec<One<'a>>, failed: &mut Failed<'a>) -> Result<()> {
    names_on_disk(dir)?;
    each(all, failed, |one| one.open.as_ref().map_or(Ok(()), |(file, path)| written(file, path)));
    // Only now, that nothing else is left to write: a disk mounted with `flush` writes at the closing, and waits 100 ms
    // each time. So all together.
    std::thread::scope(|s| {
        for open in all.iter_mut().filter_map(|one| one.open.take()) {
            // With no thread to be had it is closed here.
            let _ = std::thread::Builder::new().spawn_scoped(s, move || drop(open));
        }
    });
    Ok(())
}

/// `step` of each of `all`; one where it fails leaves them.
fn each<'a>(all: &mut Vec<One<'a>>, failed: &mut Failed<'a>, mut step: impl FnMut(&mut One<'a>) -> Result<()>) {
    for mut one in std::mem::take(all) {
        match step(&mut one) {
            Ok(()) => all.push(one),
            Err(e) => failed.push((one, e)),
        }
    }
}

/// The error of the disk `e`, for one more file.
fn again(e: &Error) -> Error {
    e.raw_os_error().map_or_else(|| Error::new(e.kind(), e.to_string()), Error::from_raw_os_error)
}

impl<'a> One<'a> {
    /// The item `n` with an empty copy in `bin`; `hidden`: those of its folder. `None`: not one that is copied there.
    fn of(n: usize, item: &Path, bin: &'a Path, hidden: &[PathBuf]) -> Option<Result<Self>> {
        let file = opened(item)?;
        let (item, was) = seen(item, &file)?;
        let (own, place) = bin_of(&item)?;
        let shared = |item: &Path| shared_with(item, hidden.iter().map(PathBuf::as_path));
        let mark = mark_to_copy(&item, &was, shared).filter(|_| own == bin)?;
        Some(Copy::made(bin, &mark).map(|copy| Self { n, item, file, was, place, copy, open: None, held: PathBuf::new() }))
    }

    fn poured(&mut self) -> Result<()> {
        // Cancel is heeded between a group and the next.
        let copy = self.copy.poured((&self.file, &self.item, &self.was), &AtomicBool::new(false))?;
        self.open = Some((copy, self.copy.at.clone()));
        Ok(())
    }

    fn noted(&mut self) -> Result<()> {
        let (paper, note, held) = self.copy.noted((&self.item, &self.was), &self.place, &mut 1)?;
        (self.open, self.held) = (Some((paper, note)), held);
        Ok(())
    }

    /// The copy takes its name; one taken meanwhile is an error, and the item goes by itself.
    fn named(&mut self) -> Result<()> {
        name_free(&self.copy.at, &self.held)?;
        self.copy.at.clone_from(&self.held);
        Ok(())
    }

    fn whole(&mut self) -> Result<()> {
        written(&self.copy.file, &self.copy.at)?;
        self.copy.whole = true;
        Ok(())
    }
}
