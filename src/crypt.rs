//! Files and folders encrypted with a password (#19), in the age format (https://age-encryption.org/v1):
//! what is encrypted here opens with `age` and `rage` too. Without the interface.
//!
//! One file becomes `photo.jpg.age`; a folder, or several items, one `Folder.zip.age`: a zip without
//! compression encrypted as it is written, so that nothing in clear touches the disk and the names
//! are hidden (`archive`). Everything is written under a hidden name of its own (`part`), which goes
//! at a failure or at Cancel, and takes its place, never over another item, only when it is whole.
//! The encrypted file is read again from the disk, decrypted and compared with the originals
//! (`verify`). Files go through in small pieces: a large video never sits whole in memory.
//!
//! The password never goes in the log nor in an error, and is wiped when dropped (`SecretString`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::replace::rights::Rights;
pub(crate) use aged::SecretString;
#[cfg(all(test, not(windows)))]
pub(crate) use disk::MOUNTS;
pub(crate) use disk::{is_at, mounted_in, two_names, volume};
#[cfg(all(test, unix))]
pub(crate) use disk::NUMBER;
pub(crate) use originals::{Destroyed, Left, Promise, Why, destroy, promise_of};

mod aged;
mod archive;
mod disk;
mod list;
mod originals;
mod part;
#[cfg(test)]
mod tests;
mod unfinished;
mod verify;

pub(crate) use disk::{FAT_MOST, file_system, holds};
#[cfg(target_os = "linux")]
pub(crate) use disk::{late_names, own_rights, written_whole};
#[cfg(test)]
pub(crate) use disk::pretend;
pub(crate) use part::{Part, tidy, tidying};
pub(crate) use unfinished::{Remaining, keep};
pub(crate) use verify::{Checked, forget_cached};

/// The ending of an encrypted file.
pub(crate) const AGE: &str = ".age";
/// The ending of an encrypted archive: a folder, or several items.
pub(crate) const ZIP_AGE: &str = ".zip.age";

/// Bytes read and written at a time.
const PIECE: usize = 64 * 1024;

/// Why a job stopped. Nothing of what it was writing is left, and the originals are untouched.
#[derive(Debug)]
pub(crate) enum Error {
    /// Cancel.
    Stopped,
    /// The password does not open the file (or the first few bytes of the file are damaged: the
    /// format cannot tell the two apart).
    WrongPassword,
    /// Not a file of age.
    NotAge,
    /// A file of a later version of age.
    NewerAge,
    /// Encrypted for a key, not with a password.
    NotPassword,
    /// It asks for more work, or memory, than a password is worth: damaged, or made on purpose.
    TooMuchWork,
    /// Damaged or cut short, about so many bytes from its start.
    Damaged(u64),
    /// An archive with a name that leads out of its folder: nothing of it is written.
    UnsafeName(String),
    /// It is already an encrypted file, under whatever name: not encrypted twice.
    Sealed(PathBuf),
    /// The disk has `free` bytes, `needed` are needed.
    NoSpace { needed: u64, free: u64 },
    /// A FAT disk holds files up to 4 GB.
    TooLargeForDisk,
    /// The original changed while it was read.
    Changed(PathBuf),
    /// The encrypted file, read again, is not as the original.
    Different(PathBuf),
    /// Another disk, or a share of the network, mounted here: one of the items chosen, or inside one.
    /// Its files are not destroyed with the others.
    OtherDisk(PathBuf),
    /// Nothing that can be encrypted among the items: only links, or files that cannot be read.
    Nothing,
    /// An original, or the encrypted file, could not be read.
    Read(PathBuf, std::io::Error),
    /// The new file could not be written.
    Write(std::io::Error),
}

/// Why an item was left out of an archive: it stays where it is, as it is.
#[derive(Debug, PartialEq, Eq, Clone)]
pub(crate) enum Skip {
    /// A link: neither it nor what it leads to is touched.
    Link,
    /// A device, a pipe, a socket.
    NotAFile,
    /// A name the archive could not give back: not text (UTF-8), or a file "a\" of Linux.
    Name,
    /// Not readable, or open in another program (Windows), with the system's words.
    Unreadable(String),
}

/// What the job is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Phase {
    #[default]
    Encrypting,
    Checking,
    Decrypting,
    /// The originals written over and deleted.
    Destroying,
}

/// How far a job is, and Cancel.
#[derive(Default)]
pub(crate) struct Progress {
    pub(crate) phase: Mutex<Phase>,
    /// The file on its way.
    pub(crate) name: Mutex<String>,
    pub(crate) done: AtomicU64,
    pub(crate) total: AtomicU64,
    pub(crate) cancel: AtomicBool,
    /// Asked by `moved`, on the thread of the job, until it says so once.
    #[cfg(test)]
    pub(crate) at_a_piece: Mutex<Option<AtAPiece>>,
}

/// What a test does at a piece of a job: whether it was the one it waited for.
#[cfg(test)]
type AtAPiece = Box<dyn FnMut(&Progress) -> bool + Send>;

impl Progress {
    /// The job of this progress stops after its first piece of `phase` and says so on the first
    /// channel, until something comes on the second or it is dropped: what a test does meanwhile
    /// comes half way, however fast the computer.
    #[cfg(test)]
    pub(crate) fn part_way(&self, phase: Phase) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (here, reached) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        *self.at_a_piece.lock().unwrap() = Some(Box::new(move |p| {
            let there = *p.phase.lock().unwrap() == phase;
            if there {
                let _ = here.send(());
                let _ = wait.recv();
            }
            there
        }));
        (reached, go)
    }

    fn start(&self, phase: Phase, total: u64) {
        *self.phase.lock().unwrap() = phase;
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    fn at(&self, path: &Path) {
        *self.name.lock().unwrap() = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    }

    fn stopped(&self) -> Result<(), Error> {
        if self.cancel.load(Ordering::Relaxed) { Err(Error::Stopped) } else { Ok(()) }
    }

    fn moved(&self, bytes: usize) {
        self.done.fetch_add(bytes as u64, Ordering::Relaxed);
        #[cfg(test)]
        {
            let mut at = self.at_a_piece.lock().unwrap();
            if at.as_mut().is_some_and(|at| at(self)) {
                *at = None;
            }
        }
    }
}

/// What `encrypt` made.
#[derive(Debug)]
pub(crate) struct Encrypted {
    /// The new file: the name asked for, or the first free one after it.
    pub(crate) path: PathBuf,
    /// How many files it holds; the folders are not counted.
    pub(crate) files: usize,
    /// The items left out, in clear where they were.
    pub(crate) skipped: Vec<(PathBuf, Skip)>,
    /// The originals, when the new file was read again and is as they are.
    pub(crate) checked: Option<Checked>,
}

/// What `decrypt` made.
#[derive(Debug)]
pub(crate) struct Decrypted {
    pub(crate) path: PathBuf,
    /// The name it has in the encrypted file: `path` has another one when this was taken.
    pub(crate) wanted: PathBuf,
}

/// `items` encrypted into the new file `wanted` (`foto.jpg.age`, `Folder.zip.age`): one file as it
/// is, a folder or several items as an archive (`is_archive`). `check`: read again from the disk and
/// compared with the originals before it takes its name.
pub(crate) fn encrypt(items: &[PathBuf], wanted: &Path, password: &SecretString, check: bool, p: &Progress) -> Result<Encrypted, Error> {
    // The tests of the windows encrypt too: no second of work for each password.
    encrypt_with(if cfg!(test) { 8 } else { aged::WORK }, items, wanted, password, check, p)
}

/// `encrypt` with the work of the password said, small in the tests.
fn encrypt_with(work: u8, items: &[PathBuf], wanted: &Path, password: &SecretString, check: bool, p: &Progress) -> Result<Encrypted, Error> {
    // Those chosen, not what is in a folder; the menus know them by name only, and read nothing.
    if let Some(sealed) = items.iter().find(|i| aged::is_sealed(i)) {
        return Err(Error::Sealed(sealed.clone()));
    }
    let mut list = list::read(items, p)?;
    p.start(Phase::Encrypting, list.size());
    let dir = wanted.parent().unwrap_or(Path::new(""));
    let needed = aged::sealed_size(if is_archive(items) { list.zip_size() } else { list.size() });
    disk::room(dir, needed)?;
    disk::file_fits(dir, needed)?;
    // One file has the permissions of its original (audit 30/12 E.51); an archive, those of a new one.
    let like = if is_archive(items) { None } else { Rights::of(&items[0]) };
    let (mut part, file) = part::Part::file_like(wanted, like.as_ref())?;
    let out = aged::seal(std::io::BufWriter::new(unfinished::Printed::new(file)), password, work)?;
    let out = if is_archive(items) { archive::write(&mut list, out, p)? } else { list.write_one(out, p)? };
    let (file, print) = out.finish().and_then(|w| w.into_inner().map_err(|e| e.into_error())).map_err(Error::Write)?.end();
    if !is_archive(items) {
        // The date of the original, which decrypting gives back; an archive has its own of each file.
        list.items[0].date(&file);
    }
    like.iter().for_each(|like| like.end(&part.path));
    crate::source::fat_names::new_on_disk(&file, &part.path).map_err(Error::Write)?;
    drop(file);
    let skipped = std::mem::take(&mut list.skipped);
    let files = list.items.iter().filter(|i| !i.dir).count();
    let checked = if check { Some(verify::check(&part.path, password, list, is_archive(items), p)?) } else { None };
    p.stopped()?;
    // From here on it can be the only copy left.
    part.keep_as(wanted)?;
    let path = part.publish(wanted)?;
    let checked = checked.map(|c| c.named(&path, print)).transpose()?;
    Ok(Encrypted { path, files, skipped, checked })
}

/// Where another disk or a share is mounted, if one of `items` is that place or holds it.
pub(crate) fn other_disk(items: &[PathBuf]) -> Option<PathBuf> {
    disk::mounted_in(items.iter().map(PathBuf::as_path)).into_iter().next().map(|(place, _)| place)
}

/// Whether `items` go in an archive: a folder, or more than one. A file alone is encrypted as it is.
pub(crate) fn is_archive(items: &[PathBuf]) -> bool {
    items.len() != 1 || items[0].symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// The encrypted `file` decrypted into its folder `dir`: the path of the new file or folder, the
/// first free name after its own when that is taken. An archive made here is unpacked: the folder it
/// holds, or, of several items, a folder with the archive's name. A zip encrypted by itself, here or
/// elsewhere, comes back as the zip it was.
pub(crate) fn decrypt(file: &Path, dir: &Path, password: &SecretString, p: &Progress) -> Result<Decrypted, Error> {
    let size = std::fs::metadata(file).map_err(|e| Error::Read(file.into(), e))?.len();
    p.start(Phase::Decrypting, size);
    p.at(file);
    let mut plain = aged::open(file, password)?;
    let own = file.file_name().unwrap_or_default().to_string_lossy();
    if archive::is_ours(&mut plain, file)? {
        return archive::unpack(plain, file, dir, strip(&own, ZIP_AGE).or(strip(&own, AGE)).unwrap_or(&own), p);
    }
    disk::room(dir, size)?;
    let wanted = dir.join(strip(&own, AGE).map_or_else(|| format!("{own}.decrypted"), str::to_string));
    let like = Rights::of(file);
    let (part, mut new) = part::Part::file_like(&wanted, like.as_ref())?;
    disk::file_fits(dir, plain.len())?;
    copy(&mut plain, &mut new, p, |e, at| aged::read_error(e, file, at))?;
    if let Ok(date) = std::fs::metadata(file).and_then(|m| m.modified()) {
        let _ = new.set_modified(date);
    }
    like.iter().for_each(|like| like.end(&part.path));
    crate::source::fat_names::new_on_disk(&new, &part.path).map_err(Error::Write)?;
    drop(new);
    p.stopped()?;
    Ok(Decrypted { path: part.publish(&wanted)?, wanted })
}

/// `name` without `end`, whatever its capitals; `None` when it does not end so, or is only that, or
/// when only dots are left ("..age"), which name a folder and not a file; Windows takes spaces after
/// them for nothing.
pub(crate) fn strip<'a>(name: &'a str, end: &str) -> Option<&'a str> {
    let at = name.len().checked_sub(end.len()).filter(|at| *at > 0 && name.is_char_boundary(*at))?;
    (name[at..].eq_ignore_ascii_case(end) && !name[..at].trim_end_matches(['.', ' ']).is_empty()).then_some(&name[..at])
}

/// All of `from` into `to`, a piece at a time, Cancel looked at before each: how many bytes.
/// `failed`: the error of a read, that many bytes from the start.
fn copy(from: &mut impl Read, to: &mut impl Write, p: &Progress, failed: impl Fn(std::io::Error, u64) -> Error) -> Result<u64, Error> {
    let mut buf = vec![0; PIECE];
    let mut done = 0;
    loop {
        p.stopped()?;
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(done),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(failed(e, done)),
        };
        to.write_all(&buf[..n]).map_err(Error::Write)?;
        done += n as u64;
        p.moved(n);
    }
}
