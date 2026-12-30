//! The archive of a folder or of several items: a zip without compression, written as a stream into
//! the encryption (`write`), and unpacked by our own code (`unpack`). Never the `extract` of the zip
//! library: an archive can come from anyone, and every name in it is looked at first (`place`).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip9::extra_fields::ExtraField;
use zip9::result::ZipError;
use zip9::write::FullFileOptions;
use zip9::{CompressionMethod, ZipArchive, ZipWriter};

use super::aged::{Plain, read_error};
use super::list::{self, List};
use super::part::Part;
use super::{Decrypted, Error, Progress, Skip};
use crate::source::fat_names;

/// The comment at the end of an archive made here: only one with it is unpacked. A zip a person
/// encrypts by itself comes back as that zip, byte for byte.
const MARK: &[u8] = b"EyeCanSee archive";

type Zip = ZipArchive<Plain>;

/// The items of `list` into `out`, and `out` back. What cannot be opened is left out, and told in
/// `list.skipped`; a file that changes while it is read stops the job.
pub(super) fn write<W: Write>(list: &mut List, out: W, p: &Progress) -> Result<W, Error> {
    let failed = |e: ZipError| Error::Write(e.into());
    let mut zip = ZipWriter::new_stream(out);
    zip.set_raw_comment(MARK.into()).map_err(failed)?;
    let mut kept = Vec::with_capacity(list.items.len());
    for mut one in std::mem::take(&mut list.items) {
        p.stopped()?;
        if one.dir {
            zip.add_directory(format!("{}/", one.entry), options(&one.path, 0).map_err(failed)?).map_err(failed)?;
        } else {
            let file = match list::open(&one.path) {
                Ok((file, stamp)) => {
                    one.stamp = stamp;
                    file
                }
                Err(e) => {
                    list.skipped.push((one.path, Skip::Unreadable(e.to_string())));
                    continue;
                }
            };
            zip.start_file(one.entry.as_str(), options(&one.path, one.stamp.len).map_err(failed)?).map_err(failed)?;
            list::send(&file, &one, &mut zip, p)?;
        }
        kept.push(one);
    }
    list.items = kept;
    if list.items.is_empty() {
        return Err(Error::Nothing);
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}

/// How the item `path` of `size` bytes is written: as it is, with its date (in this computer's time
/// for the oldest programs, and exact) and, on Linux, its permissions.
fn options(path: &Path, size: u64) -> Result<FullFileOptions<'static, 'static>, ZipError> {
    let mut o = FullFileOptions::default().compression_method(CompressionMethod::Stored).large_file(size >= u32::MAX as u64);
    let Ok(meta) = path.symlink_metadata() else { return Ok(o) };
    #[cfg(unix)]
    {
        o = o.unix_permissions(std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777);
    }
    let Ok(date) = meta.modified() else { return Ok(o) };
    if let Some(local) = dos_time(date) {
        o = o.last_modified_time(local);
    }
    // Signed in the format: up to 2038.
    match date.duration_since(UNIX_EPOCH).ok().and_then(|d| i32::try_from(d.as_secs()).ok()) {
        Some(secs) => o.with_extended_timestamp(Some(secs as u32), None, None),
        None => Ok(o),
    }
}

fn dos_time(date: SystemTime) -> Option<zip9::DateTime> {
    let t = jiff::Timestamp::try_from(date).ok()?.to_zoned_datetime(jiff::tz::TimeZone::system());
    let n = |n: i8| u8::try_from(n).ok();
    zip9::DateTime::from_date_and_time(u16::try_from(t.year()).ok()?, n(t.month())?, n(t.day())?, n(t.hour())?, n(t.minute())?, n(t.second())?).ok()
}

/// Whether the contents of `file` are an archive made here: a zip that ends with our comment.
pub(super) fn is_ours(plain: &mut Plain, file: &Path) -> Result<bool, Error> {
    let end = plain.len();
    let mut found = |at: SeekFrom, len: usize| {
        let mut buf = vec![0; len];
        plain.seek(at).and_then(|_| plain.read_exact(&mut buf)).map(|()| buf).map_err(|e| read_error(e, file, end))
    };
    if end < (MARK.len() + 4) as u64 {
        return Ok(false);
    }
    let ours = found(SeekFrom::End(-(MARK.len() as i64)), MARK.len())? == MARK && found(SeekFrom::Start(0), 2)? == b"PK";
    plain.rewind().map_err(|e| read_error(e, file, 0))?;
    Ok(ours)
}

/// An item of an archive, its name looked at.
#[derive(Debug)]
pub(super) struct Entry {
    /// As written in the archive, without the "/" of a folder.
    pub(super) name: String,
    pub(super) dir: bool,
    pub(super) size: u64,
    /// Where it goes, in the folder it is unpacked into.
    place: PathBuf,
    date: Option<SystemTime>,
    #[cfg_attr(not(unix), expect(dead_code, reason = "the permissions of Linux"))]
    mode: Option<u32>,
}

/// The archive in `plain`, the contents of `file`, and all its items; refused whole for one name
/// that leads out of its folder, or for anything `write` does not make.
pub(super) fn entries(plain: Plain, file: &Path) -> Result<(Zip, Vec<Entry>), Error> {
    let refused = |e: ZipError| zip_error(e, file, 0);
    let mut zip = ZipArchive::new(plain).map_err(refused)?;
    if zip.has_duplicate_names() {
        return Err(Error::Damaged(0));
    }
    let mut all = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let one = zip.by_index(i).map_err(refused)?;
        let name = one.name().map_err(refused)?.into_owned();
        if one.compression() != CompressionMethod::Stored || one.encrypted() || one.size() != one.compressed_size() || one.is_symlink() {
            return Err(Error::Damaged(0));
        }
        let place = place(&name, cfg!(windows)).ok_or_else(|| Error::UnsafeName(name.clone()))?;
        let exact = one.extra_data_fields().find_map(|f| match f {
            ExtraField::ExtendedTimestamp(t) => t.mod_time(),
            _ => None,
        });
        let dir = one.is_dir();
        let name = if dir { name.trim_end_matches('/').to_string() } else { name };
        all.push(Entry { name, dir, size: one.size(), place, date: exact.map(|s| UNIX_EPOCH + Duration::from_secs(s.into())), mode: one.unix_mode() });
    }
    Ok((zip, all))
}

pub(super) fn zip_error(e: ZipError, file: &Path, at: u64) -> Error {
    match e {
        ZipError::Io(e) => read_error(e, file, at),
        _ => Error::Damaged(at),
    }
}

/// Where the item `name` of an archive goes, in the folder it is unpacked into; `None` for a name
/// that could lead out of it: "../x", "/x", and on Windows "..\x", "C:x". There the characters a
/// name of Linux can have and Windows does not take become "_".
pub(super) fn place(name: &str, windows: bool) -> Option<PathBuf> {
    let name = name.strip_suffix('/').unwrap_or(name);
    let parts = name.split('/').map(|part| {
        let out = part.is_empty() || part == "." || part == ".." || part.contains('\0');
        if out || (windows && part.split('\\').any(|s| matches!(s, "" | "." | "..") || matches!(s.as_bytes(), [l, b':', ..] if l.is_ascii_alphabetic()))) {
            return None;
        }
        Some(if windows { for_windows(part) } else { part.to_string() })
    });
    parts.collect()
}

fn for_windows(part: &str) -> String {
    if crate::source::safe_name(part) && crate::source::windows_name(part) {
        return part.to_string();
    }
    let ok = |c: char| !c.is_control() && !r#"<>:"|?*\"#.contains(c);
    let kept: String = part.chars().map(|c| if ok(c) { c } else { '_' }).collect();
    let kept = match kept.trim_end_matches(['.', ' ']) {
        k if k.len() < kept.len() => format!("{k}_"),
        _ => kept,
    };
    // A name kept for a device, "NUL.jpg".
    if crate::source::windows_name(&kept) { kept } else { format!("_{kept}") }
}

/// The archive in `plain`, the contents of `file`, unpacked into `dir`: the one item it holds, or a
/// folder `own` with all of them. In a hidden folder until every file is whole.
pub(super) fn unpack(plain: Plain, file: &Path, dir: &Path, own: &str, p: &Progress) -> Result<Decrypted, Error> {
    let (mut zip, all) = entries(plain, file)?;
    let size = all.iter().fold(0u64, |sum, e| sum.saturating_add(e.size));
    p.start(super::Phase::Decrypting, size);
    super::disk::room(dir, size)?;
    super::disk::file_fits(dir, all.iter().map(|e| e.size).max().unwrap_or(0))?;
    let wanted = dir.join(own);
    let part = Part::folder(&wanted)?;
    // Open to nobody else until all in it has its own permissions (audit 30/12 E.52).
    let usual = part.path.metadata().map(|m| m.permissions());
    crate::open_copy::private(&part.path);
    for (i, one) in all.iter().enumerate() {
        p.stopped()?;
        put(&mut zip, i, one, &part.path, file, p)?;
    }
    // After what they hold, which changes them.
    for one in all.iter().rev().filter(|e| e.dir) {
        if let Ok(folder) = folder(&part.path.join(&one.place)) {
            dress(&folder, one);
        }
    }
    // The names of all it holds, before the one the user sees; on a FAT disk alone, as the copy of a folder.
    if fat_names::goes(dir) {
        fat_names::tree_on_disk(&part.path).map_err(Error::Write)?;
    }
    p.stopped()?;
    let mut tops = all.iter().filter_map(|e| e.place.components().next());
    let first = tops.next().ok_or(Error::Damaged(0))?;
    if tops.any(|t| t != first) {
        // As any new folder from here on; what the disk refuses is skipped.
        let _ = usual.and_then(|usual| std::fs::set_permissions(&part.path, usual));
        return Ok(Decrypted { path: part.publish(&wanted)?, wanted });
    }
    let wanted = dir.join(first);
    let path = super::part::rename(&part.path.join(first), &wanted)?;
    // Whole under its name: a folder that fails when asked takes nothing from it, as in `Part::publish`.
    if let Err(e) = super::part::folder_on_disk(dir) {
        log!("crypt: {path:?} has its name, not known to be on the disk: {e:?}");
    }
    Ok(Decrypted { path, wanted })
}

/// The item `i` of the archive, `one`, put in the new folder `into`.
fn put(zip: &mut Zip, i: usize, one: &Entry, into: &Path, file: &Path, p: &Progress) -> Result<(), Error> {
    let mut to = into.join(&one.place);
    p.at(&to);
    if one.dir {
        return fat_names::create_dirs(&to).map_err(Error::Write);
    }
    let folder = to.parent().unwrap_or(into).to_path_buf();
    fat_names::create_dirs(&folder).map_err(Error::Write)?;
    let mut tried = crate::temp_file::new_private(&to);
    if tried.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) {
        // "A.jpg" and "a.jpg" of Linux, on a disk where they are one name.
        let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        to = folder.join(crate::trash::free_name_by(crate::trash::Count::HERE, |n| folder.join(n).symlink_metadata().is_ok(), &name));
        tried = crate::temp_file::new_private(&to);
    }
    let mut new = tried.map_err(Error::Write)?;
    let before = p.done.load(std::sync::atomic::Ordering::Relaxed);
    let mut from = zip.by_index(i).map_err(|e| zip_error(e, file, before))?;
    let n = super::copy(&mut from, &mut new, p, |e, at| read_error(e, file, before + at))?;
    if n != one.size {
        return Err(Error::Damaged(before + n));
    }
    dress(&new, one);
    // Whole on a stick before the folder it is in has its name (audit 30/12 K30b.4).
    if fat_names::goes(&folder) {
        fat_names::new_on_disk(&new, &to).map_err(Error::Write)?;
    }
    Ok(())
}

/// The folder `path` open to have its date and its permissions changed.
fn folder(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    return std::fs::File::open(path);
    // A folder opens only with a flag of its own.
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        let mut how = std::fs::File::options();
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut how, FILE_WRITE_ATTRIBUTES);
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut how, FILE_FLAG_BACKUP_SEMANTICS);
        how.open(path)
    }
}

/// The permissions and the date of the item `one` given back to the open `new`; what the disk refuses is
/// skipped.
fn dress(new: &std::fs::File, one: &Entry) {
    if let Some(date) = one.date {
        let _ = new.set_modified(date);
    }
    #[cfg(unix)]
    if let Some(mode) = one.mode {
        // Never less than its owner needs to open it and delete it.
        let least = if one.dir { 0o700 } else { 0o600 };
        let _ = new.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode & 0o777 | least));
    }
}
