//! The originals of a job: what is in the items chosen, in the order they are written. Links are
//! never followed, and what cannot be encrypted is left out and told (`Skip`).

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Error, Progress, Skip};

/// How a file is on the disk: another content, or another file under its name, gives another one.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Stamp {
    pub(super) len: u64,
    pub(super) modified: Option<SystemTime>,
    node: Option<super::disk::Node>,
}

impl Stamp {
    pub(super) fn of(file: &File) -> std::io::Result<Self> {
        let node = super::disk::node(file)?;
        Ok(Self { node, ..Self::listed(&file.metadata()?) })
    }

    /// Its size, before it is opened.
    fn listed(meta: &Metadata) -> Self {
        Self { len: meta.len(), modified: meta.modified().ok(), node: None }
    }

    /// Whether `now` is the same file with the same content, given another name since.
    pub(super) fn renamed(&self, now: &Self) -> bool {
        let of_file = |s: &Self| (s.len, s.modified, s.node.map(|(disk, number, ..)| (disk, number)));
        of_file(self) == of_file(now)
    }

    /// Whether `now` is the file expected as `self` says; one `undated` changes meanwhile.
    pub(super) fn is(&self, now: &Self) -> bool {
        self == now || (cfg!(windows) && matches!(self.node, Some((_, _, 0, 0))) && self.renamed(now))
    }

    /// Without when anything of it changed last: what is known, from one of its names being deleted, of a file
    /// with another, which Windows changes only once that is over.
    #[cfg(windows)]
    pub(super) fn undated(self) -> Self {
        Self { node: self.node.map(|(disk, number, ..)| (disk, number, 0, 0)), ..self }
    }
}

/// A file or a folder to encrypt.
#[derive(Clone, Debug)]
pub(super) struct Original {
    pub(super) path: PathBuf,
    /// Its name in the archive, "Folder/Sub/a.jpg", without a "/" at the end.
    pub(super) entry: String,
    pub(super) dir: bool,
    /// As it was when opened to be encrypted; until then, when listed.
    pub(super) stamp: Stamp,
}

impl Original {
    /// Its date given to `new`; a disk that refuses it keeps its own.
    pub(super) fn date(&self, new: &File) {
        if let Some(date) = self.stamp.modified {
            let _ = new.set_modified(date);
        }
    }
}

pub(super) struct List {
    pub(super) items: Vec<Original>,
    pub(super) skipped: Vec<(PathBuf, Skip)>,
}

/// Everything in `items`, each folder before what it holds.
pub(super) fn read(items: &[PathBuf], p: &Progress) -> Result<List, Error> {
    let mut list = List { items: Vec::new(), skipped: Vec::new() };
    let mut names = HashSet::new();
    let archive = super::is_archive(items);
    // The next one at the end. By their parts: the system follows a link written "link/".
    let mut todo: Vec<(PathBuf, Option<String>)> = items.iter().rev().map(|i| (i.components().collect(), None)).collect();
    while let Some((path, inside)) = todo.pop() {
        p.stopped()?;
        let (meta, name) = match look(&path, archive) {
            Ok(found) => found,
            Err(why) => {
                list.skipped.push((path, why));
                continue;
            }
        };
        let entry = match inside {
            Some(folder) => format!("{folder}/{name}"),
            // Two items of two folders can have one name.
            None => {
                let free = crate::trash::free_name(&names, &name);
                names.insert(free.clone());
                free
            }
        };
        if meta.is_dir() {
            match below(&path) {
                Ok(inner) => todo.extend(inner.into_iter().rev().map(|i| (i, Some(entry.clone())))),
                Err(e) => {
                    list.skipped.push((path, Skip::Unreadable(e.to_string())));
                    continue;
                }
            }
        }
        list.items.push(Original { path, entry, dir: meta.is_dir(), stamp: Stamp::listed(&meta) });
    }
    if list.items.is_empty() { Err(Error::Nothing) } else { Ok(list) }
}

/// What `path` is, itself and not what it leads to, and its name, good for an `archive`.
fn look(path: &Path, archive: bool) -> Result<(Metadata, String), Skip> {
    let meta = path.symlink_metadata().map_err(|e| Skip::Unreadable(e.to_string()))?;
    // Windows: a junction is a link too.
    if meta.is_symlink() {
        return Err(Skip::Link);
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(Skip::NotAFile);
    }
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(Skip::Name)?;
    // Linux: a zip gives "a\" back as a folder.
    if archive && meta.is_file() && name.ends_with('\\') {
        return Err(Skip::Name);
    }
    Ok((meta, name.to_string()))
}

/// The items of the folder `dir`, by name.
fn below(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut inner = std::fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>()?;
    inner.sort();
    Ok(inner)
}

/// `path` opened to be read, if it is a file and not a link; on Windows, only if no other program
/// has it open to write, and none can while it is read.
pub(super) fn open(path: &Path) -> std::io::Result<(File, Stamp)> {
    open_as(path, File::options().read(true))
}

/// How the file at `path` is, itself and not what a link leads to, opened without reading it: also one
/// that cannot be opened for that, in use by another program (Windows) or by its permissions (Linux).
pub(super) fn peek(path: &Path) -> std::io::Result<(File, Stamp)> {
    let mut how = File::options();
    how.read(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut how, libc::O_PATH | libc::O_NOFOLLOW);
    #[cfg(all(unix, not(target_os = "linux")))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut how, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES};
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut how, FILE_READ_ATTRIBUTES);
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut how, FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = how.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let stamp = Stamp::of(&file)?;
    Ok((file, stamp))
}

/// `open`, for what `how` says.
pub(super) fn open_as(path: &Path, how: &mut std::fs::OpenOptions) -> std::io::Result<(File, Stamp)> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(how, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(how, windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
    let file = how.open(path)?;
    // Windows has no flag for it that leaves the files kept in OneDrive, or by the disk, readable.
    if !file.metadata()?.is_file() || (cfg!(windows) && !super::disk::is_at(&file, path)) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let stamp = Stamp::of(&file)?;
    Ok((file, stamp))
}

impl List {
    /// The bytes of the files.
    pub(super) fn size(&self) -> u64 {
        self.items.iter().filter(|i| !i.dir).map(|i| i.stamp.len).sum()
    }

    /// About the size of the archive: the name of each item is there twice, with its dates and sizes.
    pub(super) fn zip_size(&self) -> u64 {
        self.size() + self.items.iter().map(|i| 2 * i.entry.len() as u64 + 256).sum::<u64>()
    }

    /// The only file of the list into `out`.
    pub(super) fn write_one<W: Write>(&mut self, mut out: W, p: &Progress) -> Result<W, Error> {
        let one = &mut self.items[0];
        let (file, stamp) = open(&one.path).map_err(|e| Error::Read(one.path.clone(), e))?;
        one.stamp = stamp;
        send(&file, one, &mut out, p)?;
        Ok(out)
    }
}

/// The original `one`, open as `file`, into `out`: the bytes it had when opened, no more and no
/// less, and nothing of it changed meanwhile.
pub(super) fn send(mut file: &File, one: &Original, out: &mut impl Write, p: &Progress) -> Result<(), Error> {
    use std::io::Read;
    p.at(&one.path);
    let read = |e| Error::Read(one.path.clone(), e);
    let sent = super::copy(&mut file.take(one.stamp.len), out, p, |e, _| read(e))?;
    let more = file.read(&mut [0]).map_err(read)?;
    if sent != one.stamp.len || more != 0 || Stamp::of(file).map_err(read)? != one.stamp {
        return Err(Error::Changed(one.path.clone()));
    }
    Ok(())
}
