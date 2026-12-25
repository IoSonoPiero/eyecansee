//! Trash folders, deletion, putting items back, and the hidden files of a "Save" over an image
//! (`source::Store` methods and the name helpers they share). Local files go to the system trash
//! (the `trash` crate); phones and servers use `.EyeCanSee-trash/` inside the folder.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::decode::is_media;
use crate::settings::RemoteDelete;
use crate::source::{dal_delete, in_gvfs, local_path, name, parent, Error, File, Store, NOT_FOUND};

/// Hidden folder, next to the image, where images deleted on phones and servers go.
pub const TRASH_DIR: &str = ".EyeCanSee-trash";

/// Endings of the hidden names an image has while it is saved over itself (`loader::replace`):
/// the new file is written as ".name.eyecansee-new", the original waits as ".name.eyecansee-old"
/// until the new one has taken its name. A file with more than one name (hard links) is
/// replaced by copying the new file into it: the new file, whole, waits as
/// ".name.eyecansee-inplace" until that copy is finished (`replace::copy_in_place`). A file
/// replaced by a paste, where the new one cannot be renamed over it, waits as
/// ".name.eyecansee-aside" (`aside_name`): never the name of a save's original, which a save cut
/// short may have left and is never touched by a paste (issue #91). The original of a move steps
/// aside as ".name.eyecansee-moving" for a moment (`moving_name`), to tell whether the item it
/// would replace is itself (`transfer::originals::not_the_same`).
pub(crate) const NEW: &str = ".eyecansee-new";
pub(crate) const OLD: &str = ".eyecansee-old";
pub(crate) const INPLACE: &str = ".eyecansee-inplace";
pub(crate) const ASIDE: &str = ".eyecansee-aside";
pub(crate) const MOVING: &str = ".eyecansee-moving";
const ENDS: [&str; 5] = [NEW, OLD, INPLACE, ASIDE, MOVING];
/// The ending of a copy back of an Undo on its way (`back_name`): not a leftover to recover.
const BACK: &str = ".eyecansee-back";
/// The ending of a file or folder being encrypted or decrypted (`part_name`).
const PART: &str = ".eyecansee-part";
/// The ending of a file being pasted (`paste_name`), before its 8 hexadecimal digits.
const PASTE: &str = ".eyecansee-paste-";

/// Images being saved over themselves: `Store::recover` leaves their hidden files alone.
pub static SAVING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// How long the new file of a save on a server must stay as it is, same size and same date,
/// before it is taken for the rest of a save cut short (audit 2.29 (h)).
const QUIET: Duration = Duration::from_secs(5 * 60);

/// The new files of saves seen on servers (`Store::quiet`): server and path, size and date, and
/// when this process first saw them so.
static SEEN_NEW: Mutex<BTreeMap<String, (u64, String, Instant)>> = Mutex::new(BTreeMap::new());

/// Originals of a move, a save or a paste this process may have left under their hidden name
/// (`Store::left_aside`), by server and path (`Store::aside_key`), each with the key of its
/// folder and its path (a folder's ending in "/"): theirs is no other computer's move on its way,
/// so `Store::quiet` answers at once for them, and the next listing of their folder gives the
/// name back instead of one 5 minutes later (`QUIET`). Each is forgotten as soon as a listing of
/// its folder does not show it and, asked itself, it is not there either (`Store::unlisted_aside`:
/// its name given back, or the rename never made): remembered for ever, the original of another
/// computer's move with that name would have been given its name back at once, halfway through.
static LEFT_ASIDE: Mutex<BTreeMap<String, (String, String)>> = Mutex::new(BTreeMap::new());

/// Whether `file` (`key`: its server and path) was seen with the same size and date at least
/// `QUIET` before `now`, by this computer's clock; a file seen for the first time, or changed
/// since, is remembered from `now`. Its date is never compared with this computer's clock: it is
/// the server's, which may be off, and LIST gives it in the server's time zone, to the minute.
pub(crate) fn settled(seen: &mut BTreeMap<String, (u64, String, Instant)>, key: &str, file: &File, now: Instant) -> bool {
    let quiet = match seen.get(key) {
        Some((size, modified, since)) if *size == file.size && *modified == file.modified => now.saturating_duration_since(*since) >= QUIET,
        _ => {
            seen.insert(key.to_string(), (file.size, file.modified.clone(), now));
            false
        }
    };
    // What was seen a day ago and not again: a file gone, or a folder not opened since.
    seen.retain(|k, (_, _, since)| k == key || now.saturating_duration_since(*since) < 24 * Duration::from_secs(3600));
    quiet
}

/// The longest name disks take: 255 bytes on Linux, 255 UTF-16 units on Windows (never more
/// than the bytes of the same name).
const NAME_MAX: usize = 255;

/// The longest hidden name, in bytes: a phone takes and tells 254 UTF-16 units at most (MTP), and
/// refused the save over a file whose name has 240-254 characters (24/12). Up to 0.79.0 it was
/// `NAME_MAX`: a name cut then is still told (`is_hidden`).
const HIDDEN_MAX: usize = mtp_rs::mtp::MAX_NAME_UNITS;

/// The two hidden paths of `path` while it is saved over itself: new file, original.
pub fn save_names(path: &str) -> (String, String) {
    let (dir, own) = (parent(path), name(path));
    (format!("{dir}{}", hidden(own, NEW)), format!("{dir}{}", hidden(own, OLD)))
}

/// The hidden path a file `path` replaced by a paste waits under until the new file has its name.
pub fn aside_name(path: &str) -> String {
    format!("{}{}", parent(path), hidden(name(path), ASIDE))
}

/// The hidden path the original `path` of a move steps aside under for a moment (`MOVING`).
pub fn moving_name(path: &str) -> String {
    format!("{}{}", parent(path), hidden(name(path), MOVING))
}

/// Whether the hidden name an original `name` of a move steps aside under (`moving_name`) holds
/// the whole of it: at most 236 bytes. Over that it is cut, and a listing gives such an original
/// its name back only by the names there (`owner`), never while it is aside: a move does not put
/// it aside (`transfer::originals`, Piero, 7/12).
pub fn moving_name_whole(name: &str) -> bool {
    1 + name.len() + MOVING.len() <= HIDDEN_MAX
}

/// Whether a folder's name is that of a folder a move put aside (`moving_name`), or a restore that
/// replaces it (`aside_name`, D320): the only hidden folders `Store::recover` puts back.
pub fn moved_aside(name: &str) -> bool {
    name.starts_with('.') && (name.ends_with(MOVING) || name.ends_with(ASIDE))
}

/// The hidden path of the whole new version of `path` while it is copied into `path` in place.
pub fn in_place_name(path: &str) -> String {
    format!("{}{}", parent(path), hidden(name(path), INPLACE))
}

/// The `n`-th hidden path next to `path` that an item copied back by an Undo from another disk is
/// made under until it is whole (D16B, `file_undo::back_with`): ".name.eyecansee-back", then
/// "-2", "-3"... Not one of `ENDS`: `Store::recover` would give a half copy left by a close that
/// did not wait the item's name, the very thing the hidden name is for. Such a copy stays hidden,
/// named in the log (Piero, 19/12).
pub fn back_name(path: &std::path::Path, n: usize) -> std::path::PathBuf {
    let own = path.file_name().map(|o| o.to_string_lossy().into_owned()).unwrap_or_default();
    let end = if n == 0 { BACK.to_string() } else { format!("{BACK}-{}", n + 1) };
    path.with_file_name(hidden(&own, &end))
}

/// The `n`-th hidden path next to `path` under which an encrypted or decrypted file or folder is made
/// (#19, `crypt::part`): ".name.eyecansee-part", then "-2", "-3"... Not one of `ENDS`: `Store::recover`
/// would give a half file left by a crash the name, looking whole.
pub fn part_name(path: &std::path::Path, n: usize) -> std::path::PathBuf {
    let own = path.file_name().map(|o| o.to_string_lossy().into_owned()).unwrap_or_default();
    let end = if n == 0 { PART.to_string() } else { format!("{PART}-{}", n + 1) };
    path.with_file_name(hidden(&own, &end))
}

/// Whether `name` is one of `part_name`.
pub fn is_part(name: &str) -> bool {
    name.starts_with('.') && name.rsplit_once(PART).is_some_and(|(_, n)| n.is_empty() || n.strip_prefix('-').is_some_and(|n| n.parse::<usize>().is_ok()))
}

/// The hidden path a new file pasted as `path` is written under until it is whole (D16D,
/// `replace::fresh`): ".name.eyecansee-paste-" and 8 digits, others for each file and each run, so
/// that one left by a crash, or being written by another window or computer, is not in the way. Not one of `ENDS`:
/// `Store::recover` would give a half file its name. So is any other new file (Save as…, Convert).
pub fn paste_name(path: &str) -> String {
    paste_name_ending(path, None)
}

/// `paste_name` with `.ext` after it (at most 10 letters and digits), for a file FFmpeg writes: it
/// picks the kind of the file by its extension.
pub fn paste_name_ending(path: &str, ext: Option<&str>) -> String {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: std::sync::LazyLock<AtomicU32> = std::sync::LazyLock::new(|| AtomicU32::new(RandomState::new().hash_one(std::process::id()) as u32));
    let ext = ext.map(|e| format!(".{e}")).unwrap_or_default();
    format!("{}{}", parent(path), hidden(name(path), &format!("{PASTE}{:08x}{ext}", NEXT.fetch_add(1, Ordering::Relaxed))))
}

/// The extension of `name` when it is a plain one: at most 10 letters and digits.
pub fn plain_ext(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, e)| e).filter(|e| (1..=10).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// The name pasted under the hidden name `name` (its beginning and a hash, when it was cut);
/// `None` when it is not one of `paste_name`, or of `paste_name_ending`.
fn pasted(name: &str) -> Option<&str> {
    let (own, end) = name.strip_prefix('.')?.rsplit_once(PASTE)?;
    let digits = plain_ext(end).map_or(end, |e| &end[..end.len() - e.len() - 1]);
    (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then_some(own)
}

/// Whether `name` is one of `paste_name`, or of `paste_name_ending`.
pub fn is_paste(name: &str) -> bool {
    pasted(name).is_some()
}

/// ".name" + `end`; for a name too long for that (a paste over a file of 240-255 characters
/// failed with "name not accepted"), the name cut, with "~" and a hash of the whole name, to fit.
pub(crate) fn hidden(own: &str, end: &str) -> String {
    hidden_in(HIDDEN_MAX, own, end)
}

/// Whether `left` is the hidden name of `own` that ends in `end`; up to 0.79.0 they had one byte more.
fn is_hidden(left: &str, own: &str, end: &str) -> bool {
    [HIDDEN_MAX, NAME_MAX].into_iter().any(|max| hidden_in(max, own, end) == left)
}

/// The hidden name of `own` that ends in `end` among `names`, also as up to 0.79.0 (`is_hidden`).
pub(crate) fn hidden_there<'a>(names: &'a HashSet<String>, own: &str, end: &str) -> Option<&'a str> {
    names.iter().find(|n| n.ends_with(end) && is_hidden(n, own, end)).map(String::as_str)
}

pub(crate) fn hidden_in(max: usize, own: &str, end: &str) -> String {
    let full = format!(".{own}{end}");
    if full.len() <= max {
        return full;
    }
    let tag = format!("~{:08x}", fnv(own));
    let mut cut = max - 1 - tag.len() - end.len();
    while !own.is_char_boundary(cut) {
        cut -= 1;
    }
    format!(".{}{tag}{end}", &own[..cut])
}

/// FNV-1a, 32 bits: the same on every system and in every version.
fn fnv(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Is this name one of `save_names`?
pub fn leftover(name: &str) -> bool {
    name.starts_with('.') && ENDS.iter().any(|end| name.ends_with(end))
}

/// The name between "." and the ending of a name of `save_names`, and whether it was cut
/// (`hidden`): then only the image's own name gives it back (`owner`).
fn inner(name: &str) -> Option<(&str, bool)> {
    let n = name.strip_prefix('.')?;
    let n = ENDS.iter().find_map(|end| n.strip_suffix(end))?;
    Some((n, cut(name, n)))
}

/// Whether `n`, what a hidden `name` holds of the item's own, is only its beginning (`hidden`).
fn cut(name: &str, n: &str) -> bool {
    let tagged = n.rsplit_once('~').is_some_and(|(_, h)| h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    tagged && name.len() + 3 >= HIDDEN_MAX
}

/// The image a name of `save_names`, or of `paste_name`, belongs to: an error about the hidden file
/// names the image (#90), the beginning of it for a cut name. Any other name as it is.
pub fn saved_image(name: &str) -> &str {
    match inner(name).or_else(|| pasted(name).map(|n| (n, cut(name, n)))) {
        Some((n, true)) => n.rsplit_once('~').map_or(n, |(start, _)| start),
        Some((n, false)) => n,
        None => name,
    }
}

/// The image the hidden file `own` of `dir` belongs to: its name; for a cut name, the one among
/// `names` (and the images being saved there) that gives it.
fn owner(dir: &str, own: &str, names: &HashSet<String>) -> Option<String> {
    let (n, cut) = inner(own)?;
    if !cut {
        return Some(n.to_string());
    }
    let end = ENDS.into_iter().find(|end| own.ends_with(end))?;
    let saving: Vec<String> = SAVING.lock().unwrap().iter().filter(|p| parent(p) == dir).map(|p| name(p).to_string()).collect();
    names.iter().chain(&saving).find(|n| is_hidden(own, n, end)).cloned()
}

impl Store {
    /// `owner`, with two more places to find a cut name in: the names the sidecars of the photos
    /// `names` would have, and those of the jobs of this computer cut short (`save_lock::left_name`).
    fn owner(&self, dir: &str, own: &str, names: &HashSet<String>) -> Option<String> {
        owner(dir, own, names).or_else(|| {
            let end = ENDS.into_iter().find(|end| own.ends_with(end))?;
            let is = |n: &str| is_hidden(own, n, end);
            let side = names.iter().flat_map(|n| crate::sidecar::names(n)).find(|n| is(n));
            side.or_else(|| crate::save_lock::left_name(self, dir, is))
        })
    }
}

/// Whether the hidden name of `own` holds only its beginning (`hidden`), with any of `ENDS`.
pub(crate) fn hidden_cut(own: &str) -> bool {
    ENDS.iter().any(|end| 1 + own.len() + end.len() > HIDDEN_MAX)
}

/// Is the hidden file `file` of `dir` that of an image this process is saving (`SAVING`)?
/// `Store::recover` leaves it alone, so a listing need not even look (audit 2.24).
pub(crate) fn being_saved(dir: &str, file: &File) -> bool {
    image_of(dir, file).is_some_and(|image| SAVING.lock().unwrap().contains(&image))
}

/// The path of the image of `dir` whose save made the hidden file `file`; `None` for a cut name
/// that no save of this process tells (`owner`).
pub(crate) fn image_of(dir: &str, file: &File) -> Option<String> {
    owner(dir, name(&file.path), &HashSet::new()).map(|image| format!("{dir}{image}"))
}

/// How many names Keep both and Save next to it (`kept::start`) ask a server for, each taken by an
/// item its listing leaves out: one that says yes to any name does not keep them for ever.
pub(crate) const UNLISTED_TRIES: usize = 100;

/// What to do when an item put back from the trash finds its name taken (`Store::restore`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conflict {
    Ask,
    Replace,
    KeepBoth,
    Merge,
}

/// Is this the trash folder of some folder?
pub fn is_trash(path: &str) -> bool {
    path.ends_with('/') && name(path) == TRASH_DIR
}

/// Is the folder `dir` the trash folder of some folder, or anywhere inside one?
pub fn of_trash(dir: &str) -> bool {
    dir.split('/').any(|n| n == TRASH_DIR)
}

/// Is this item inside a trash folder? Android's trashed files count too.
pub fn in_trash(path: &str) -> bool {
    is_trash(&parent(path)) || android_trashed(name(path)).is_some()
}

/// The original name of a file Android's gallery put in its trash (30 days, then deleted):
/// ".trashed-<expiry seconds>-<name>", hidden, still in its folder. Only images and videos.
pub fn android_trashed(name: &str) -> Option<&str> {
    let rest = name.strip_prefix(".trashed-")?;
    let (expiry, own) = rest.split_once('-')?;
    (!expiry.is_empty() && expiry.bytes().all(|b| b.is_ascii_digit()) && is_media(own)).then_some(own)
}

/// The trash an item belongs to: the folder of an item of a trash folder, the folder's trash
/// for an Android trashed file (which lies in the folder itself).
pub fn trash_of(path: &str) -> String {
    let dir = parent(path);
    if android_trashed(name(path)).is_some() { format!("{dir}{TRASH_DIR}/") } else { dir }
}

/// The folder whose listing shows an item: an Android trashed file is listed in its folder's
/// trash, not in the folder.
pub fn listed_in(path: &str) -> String {
    if android_trashed(name(path)).is_some() { trash_of(path) } else { parent(path) }
}

/// The name to show for an item: a trashed Android file by its original name.
pub fn shown(path: &str) -> &str {
    android_trashed(name(path)).unwrap_or(name(path))
}

/// Where Restore puts an item of a trash back, and the name it gets there: an Android trashed file
/// in its own folder (where it lies), by its original name; an item of a trash folder in the
/// folder containing the trash.
pub fn restore_place(path: &str) -> (String, &str) {
    match android_trashed(name(path)) {
        Some(own) => (parent(path), own),
        None => (parent(&parent(path)), name(path)),
    }
}

/// `name` if free, otherwise "name (2).ext", "name (3).ext"… as file managers do. A name that
/// differs from one of `taken` only by upper and lower case is not free: on Windows, on FAT and
/// exFAT and on phones "A.JPG" and "a.jpg" are one file, and the new one would take its place.
/// A name too long for the number is cut (`numbered`), here as this computer's disks count it;
/// where it goes to a phone or a server, `Store::free_name`.
pub fn free_name(taken: &HashSet<String>, name: &str) -> String {
    free_name_by(Count::HERE, |n| is_taken(taken, n), name)
}

/// `free_name` where names are counted as `count` says, asking `taken` whether a name is taken: for
/// names not gathered in a set (Save as… at every frame, audit 3.10), compared with `same_name`.
pub fn free_name_by(count: Count, taken: impl Fn(&str) -> bool, name: &str) -> String {
    if !taken(name) {
        return name.to_string();
    }
    (2..).map(|n| numbered(name, n, |new| count.fits(name, new))).find(|n| !taken(n)).unwrap_or_default()
}

/// In what a place counts the length of a name, never more than `NAME_MAX` (NOM255).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Count {
    /// Linux, and a server, which does not say.
    Bytes,
    /// UTF-16 units: Windows.
    Units,
    /// UTF-16 units, one fewer (MTP).
    Phone,
}

impl Count {
    /// Of this computer's disks.
    pub const HERE: Count = if cfg!(windows) { Count::Units } else { Count::Bytes };

    /// Whether the name `new`, made from `own`, is not too long. An `own` of more bytes than the most
    /// lies on a disk that counts units, whatever `self` (exFAT on Linux).
    pub(crate) fn fits(self, own: &str, new: &str) -> bool {
        match self {
            Count::Phone => new.encode_utf16().count() <= mtp_rs::mtp::MAX_NAME_UNITS,
            Count::Bytes if own.len() <= NAME_MAX => new.len() <= NAME_MAX,
            _ => new.encode_utf16().count() <= NAME_MAX,
        }
    }
}

impl Store {
    /// How this place counts the length of a name.
    pub(crate) fn count(&self) -> Count {
        match self {
            Store::Dal(_) => Count::HERE,
            Store::Mtp(_) => Count::Phone,
            Store::Sftp(_) | Store::Ftp(_) => Count::Bytes,
        }
    }

    /// `free_name` for an item of this place.
    pub(crate) fn free_name(&self, taken: &HashSet<String>, name: &str) -> String {
        free_name_by(self.count(), |n| is_taken(taken, n), name)
    }
}

/// "name (n).ext", what is before the extension cut at its end until `fits` says yes, never within
/// a letter with its accents or an emoji of several signs.
pub(crate) fn numbered(name: &str, n: usize, fits: impl Fn(&str) -> bool) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let (stem, ext) = name.rfind('.').filter(|dot| *dot > 0).map_or((name, ""), |dot| name.split_at(dot));
    // An ending that leaves no room for a name before it is cut as the rest.
    for (stem, ext) in [(stem, ext), (name, "")] {
        for (i, last) in stem.grapheme_indices(true).rev() {
            let new = format!("{} ({n}){ext}", &stem[..i + last.len()]);
            if fits(&new) {
                return new;
            }
        }
    }
    format!("{stem} ({n}){ext}")
}

/// Whether two names are one, upper and lower case being the same (`free_name`).
pub fn same_name(a: &str, b: &str) -> bool {
    a == b || a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// Whether `name` is among `taken`, upper and lower case being the same: on Windows, on FAT and
/// exFAT and on phones the other name is the same file (`free_name`).
pub fn is_taken(taken: &HashSet<String>, name: &str) -> bool {
    let lower = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<Vec<char>>();
    taken.contains(name) || {
        let wanted = lower(name);
        taken.iter().any(|t| t.chars().flat_map(char::to_lowercase).eq(wanted.iter().copied()))
    }
}

/// The name among `taken` that `name` is, upper and lower case being the same (`is_taken`): the
/// name as it is there, for a question about it ("A.JPG" for "a.jpg"). `name` itself when it is
/// there; of two others, the first in order.
pub fn taken_as<'a>(taken: &'a HashSet<String>, name: &str) -> Option<&'a str> {
    taken.get(name).or_else(|| taken.iter().filter(|t| same_name(t, name)).min()).map(String::as_str)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Deletion {
    SystemTrash,
    TrashFolder,
    Permanent,
}

impl Store {
    /// Files left by a "Save" or a paste cut short (the app closed, the phone unplugged): a new
    /// file goes, it may be incomplete; an original whose name is free takes it back. An original
    /// next to its new version goes where a deletion would: the save had worked (`original_left`,
    /// SALKILL). A new file alone, its name free and no original waiting, is
    /// whole: on a phone the original is deleted before the new file is renamed (`replace::
    /// put_in_place`), and only that rename was missing; it takes the name. A new file that was
    /// being copied into its image in place (hard links) is whole, and the image may be cut: the
    /// copy is made again, or the new file takes the name if it is free. A file a paste put aside
    /// (`aside_name`) is an original too, and the one that gets the name back before an older
    /// original a save left; next to its new version it is seen under a free name (`asides_back`,
    /// D328). So is the original a move put aside (`moving_name`, audit F.7 of
    /// 27/11), a file or a folder, which gets its name back when it is free. Whether it touched
    /// anything: only then is the folder worth listing again (audit 2.24).
    pub(crate) async fn recover(&self, dir: &str, leftovers: &[File]) -> bool {
        self.recover_at(dir, leftovers, Instant::now()).await
    }

    /// `recover`, `now` by this computer's clock. On a server a new file may be another
    /// computer's save on its way (`SAVING` holds only this process's): it is touched only once
    /// it has stayed as it is for a while (`settled`), audit 2.29 (h).
    pub(crate) async fn recover_at(&self, dir: &str, leftovers: &[File], now: Instant) -> bool {
        // What a Restore with Replace of this process left aside (D320).
        let settled = crate::restore_over::settle(self, dir).await;
        let Ok(names) = self.names(dir).await else { return settled };
        let (mut touched, mut asides) = (settled, Vec::new());
        for file in leftovers {
            let (path, own) = (&file.path, name(&file.path));
            if settled && !names.contains(own) {
                continue;
            }
            if own.ends_with(ASIDE) {
                // Gone since the listing: its job is over. FTP may not list it (`unlisted_aside`).
                if (names.contains(own) || matches!(self, Store::Ftp(_))) && let Some(original) = self.owner(dir, own, &names) {
                    asides.push((original, file));
                }
                continue;
            }
            // An original a move put aside on a server may be another computer's move on its way.
            if (own.ends_with(NEW) || own.ends_with(MOVING)) && !self.quiet(file, now) {
                log!("recover {path:?}: a server's new file or original put aside, still changing or seen for the first time: left");
                continue;
            }
            let Some(original) = self.owner(dir, own, &names) else {
                // A cut name whose image is not there: a new file goes, an original stays hidden. On a
                // phone the new file stays too: its original is deleted before it has the name.
                if own.ends_with(NEW) && inner(own).is_some() && !matches!(self, Store::Mtp(_)) {
                    let r = self.delete(path, Deletion::Permanent).await;
                    log!("recover {path:?}, its image unknown: {r:?}");
                    touched = true;
                }
                continue;
            };
            let original = original.as_str();
            if SAVING.lock().unwrap().contains(&format!("{dir}{original}")) {
                continue;
            }
            // Another window's save (#130, audit 8/12 F.1).
            if crate::save_lock::being_saved_at(self, &format!("{dir}{original}")) {
                log!("recover {path:?}: its image is being saved in another window: left");
                continue;
            }
            // A file a paste put aside is the newer original: it takes the name before a save's.
            let there = |end| hidden_there(&names, original, end).is_some();
            let aside = there(ASIDE);
            let waiting = aside || there(OLD);
            let r = if own.ends_with(INPLACE) && names.contains(original) {
                self.copy_again(path, &format!("{dir}{original}")).await
            } else if own.ends_with(INPLACE) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(NEW) && !waiting && !names.contains(original) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(NEW) {
                if Box::pin(self.save_in_doubt(dir, original, &names)).await {
                    log!("recover {path:?}: its original there too, next to a photo that may be another: left");
                    continue;
                }
                self.delete(path, Deletion::Permanent).await
            } else if !names.contains(original) && !(aside && own.ends_with(OLD)) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(OLD) && names.contains(original) {
                let Some(r) = Box::pin(self.original_left(dir, original, file, &names, now)).await else { continue };
                r
            } else {
                continue;
            };
            log!("recover {path:?}: {r:?}");
            touched = true;
        }
        // Last: a new file or a save's original beside them is told by their hidden names.
        let back = !asides.is_empty() && self.asides_back(dir, asides, &names, now).await;
        touched || back
    }

    /// The original of a move this process put aside at `path` (`moving_name`), or of a save or a
    /// paste (`save_names`, `aside_name`; #459), that may not have its name back: remembered for
    /// `quiet` and `unlisted_aside` (`LEFT_ASIDE`).
    pub(crate) fn left_aside(&self, path: &str) {
        if let (Some(key), Some(folder)) = (self.aside_key(path), self.aside_key(&parent(path))) {
            log!("aside: {path:?} may be left hidden, its name given back at the next listing");
            LEFT_ASIDE.lock().unwrap().insert(key, (folder, path.to_string()));
        }
    }

    /// Whether the original at `path` is remembered as `left_aside` (for the tests).
    #[cfg(test)]
    pub(crate) fn left_aside_remembered(&self, path: &str) -> bool {
        self.aside_key(path).is_some_and(|k| LEFT_ASIDE.lock().unwrap().contains_key(&k))
    }

    /// A listing of `dir` read, with its hidden files `leftovers`: the originals `left_aside` in
    /// it that it does not show are not hidden there (any longer), and are forgotten. The caller
    /// adds those still there first (`unlisted_aside`).
    pub(crate) fn seen_aside(&self, dir: &str, leftovers: &[File]) {
        if LEFT_ASIDE.lock().unwrap().is_empty() {
            return;
        }
        let Some(folder) = self.aside_key(dir) else { return };
        let shown: HashSet<String> = leftovers.iter().filter_map(|f| self.aside_key(&f.path)).collect();
        LEFT_ASIDE.lock().unwrap().retain(|key, (f, _)| *f != folder || shown.contains(key));
    }

    /// The originals `left_aside` in `dir` that its listing (`leftovers`, its hidden files) does
    /// not show, still there under their hidden name, each asked itself (`Store::there`): an FTP
    /// server may leave the hidden names out of its listings (vsftpd, `force_dot_files` off by
    /// default: D14 of 16/12), and such an original was forgotten and stayed hidden for good. For
    /// `recover`, which gives them their name back. Nothing to ask while none is remembered.
    pub(crate) async fn unlisted_aside(&self, dir: &str, leftovers: &[File]) -> Vec<File> {
        let Some(folder) = self.aside_key(dir).filter(|_| !LEFT_ASIDE.lock().unwrap().is_empty()) else { return Vec::new() };
        let shown: HashSet<String> = leftovers.iter().filter_map(|f| self.aside_key(&f.path)).collect();
        let asked: Vec<String> = LEFT_ASIDE.lock().unwrap().iter().filter(|(key, (f, _))| *f == folder && !shown.contains(*key)).map(|(_, (_, path))| path.clone()).collect();
        let mut there = Vec::new();
        for path in asked {
            if self.there(&path).await {
                log!("move: {path:?} left aside, not listed but there");
                there.push(File { path, size: 0, modified: String::new() });
            }
        }
        there
    }

    /// What `LEFT_ASIDE` remembers the item at `path` by: its `shared_key`, a folder's without its
    /// last "/".
    pub(crate) fn aside_key(&self, path: &str) -> Option<String> {
        let file = File { path: path.trim_end_matches('/').to_string(), size: 0, modified: String::new() };
        self.shared_key(&file, crate::devices::on_network)
    }

    /// Whether a save's new file `file` may be touched: at once where only this computer writes
    /// (a disk, a phone), on a server or a share of the network once it has stayed as it is
    /// (`settled`), or at once for an original this process left aside (`LEFT_ASIDE`).
    pub(crate) fn quiet(&self, file: &File, now: Instant) -> bool {
        let Some(key) = self.shared_key(file, crate::devices::on_network) else { return true };
        if self.aside_key(&file.path).is_some_and(|k| LEFT_ASIDE.lock().unwrap().contains_key(&k)) {
            return true;
        }
        let mut seen = SEEN_NEW.lock().unwrap();
        let quiet = settled(&mut seen, &key, file, now);
        if quiet {
            seen.remove(&key);
        }
        quiet
    }

    /// What a save's new file `file` is remembered by (`quiet`) where other computers may write
    /// too: its server and its path, or its path on a share of the network mounted as a folder or
    /// a drive (`network`, audit F.10 of 27/11). `None` where only this computer writes (a disk,
    /// a phone).
    fn shared_key(&self, file: &File, network: impl Fn(&std::path::Path) -> bool) -> Option<String> {
        // The server by its address, not by its connection: one dropped when the folder is left
        // and made anew when it is opened again is the same server.
        let server = match self {
            Store::Ftp(s) => s.place(),
            Store::Sftp(s) => s.place(),
            Store::Dal(_) => {
                let local = self.local_file(&file.path)?;
                return network(&local).then(|| format!("file {}", local.display()));
            }
            Store::Mtp(_) => return None,
        };
        Some(format!("{server} {}", file.path))
    }

    /// The whole new file `from`, left by a copy in place cut short, copied into `to` again. Only
    /// a local file is copied in place; on any other store it is left as it is.
    async fn copy_again(&self, from: &str, to: &str) -> Result<(), Error> {
        let detail = |e: &dyn std::fmt::Display| ("error-detail", e.to_string());
        let Store::Dal(op) = self else { return Err(detail(&"not a local file, left")) };
        if op.info().scheme() != "fs" {
            return Err(detail(&"not a local file, left"));
        }
        let (from, to) = (local_path(op, from), local_path(op, to));
        tokio::task::spawn_blocking(move || crate::replace::copy_in_place(&from, &to)).await.map_err(|e| detail(&e))?.map_err(|e| detail(&e))
    }

    /// What deleting `path` does: local files go to the system trash unless `local_permanent`;
    /// with Windows' Recycle Bin switched off, for good for Delete and into our trash folder for
    /// the others (`check`, #432); phones and servers (also when mounted by gvfs, which has no
    /// trash) follow `remote`.
    pub fn deletion(&self, path: &str, local_permanent: bool, remote: RemoteDelete, check: crate::recycle_bin::Check) -> Deletion {
        match self {
            // By the disk's Recycle Bin (`recycle_bin::deletion`), not read when the Options say
            // "for good": on a Windows USB stick, card or network drive our own trash folder.
            Store::Dal(op) if op.info().scheme() == "fs" && !in_gvfs(&op.info().root(), path) => {
                let bin = if local_permanent { crate::recycle_bin::Bin::On } else { crate::recycle_bin::of(&local_path(op, path)) };
                crate::recycle_bin::deletion(local_permanent, bin, check)
            }
            _ if remote == RemoteDelete::Permanent => Deletion::Permanent,
            _ => Deletion::TrashFolder,
        }
    }

    /// Why Windows' Recycle Bin of the disk of `path`, a file of this computer, is switched off;
    /// `None` when it is not, or for anything else (#432 d).
    pub fn bin_off(&self, path: &str) -> Option<crate::recycle_bin::Off> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" && !in_gvfs(&op.info().root(), path) => match crate::recycle_bin::of(&local_path(op, path)) {
                crate::recycle_bin::Bin::Off(off) => Some(off),
                _ => None,
            },
            _ => None,
        }
    }

    /// Deletes an image, or a folder (path ending in "/") with everything inside it.
    pub async fn delete(&self, path: &str, how: Deletion) -> Result<(), Error> {
        #[cfg(test)]
        crate::aside_back::tests::before_a_step();
        crate::open_copy::forget(self, path);
        let detail = |e: &dyn std::fmt::Display| ("error-detail", e.to_string());
        match (self, how) {
            (Store::Dal(op), Deletion::SystemTrash) => {
                let full = local_path(op, path);
                tokio::task::spawn_blocking(move || ::trash::delete(&full)).await.map_err(|e| detail(&e))?.map_err(|e| detail(&e))
            }
            (Store::Dal(op), Deletion::Permanent) => dal_delete(op, path).await,
            (_, Deletion::TrashFolder) => self.to_trash_folder(path, name(path)).await,
            (Store::Mtp(phone), _) => phone.delete(path).await,
            (Store::Sftp(server), _) => server.delete(path).await,
            (Store::Ftp(server), _) => server.delete(path).await,
        }
    }

    /// The names in the trash folder `trash`; none when it is not there. Any other error stops:
    /// taken for empty, the trash would get an item with the name of one already there, which a
    /// rename on this computer or an FTP server replaces (audit 2.23). A server may answer for a
    /// missing folder with another error than "not found": then the folder holding the trash says
    /// whether there is one.
    pub async fn trash_names(&self, trash: &str) -> Result<HashSet<String>, Error> {
        match self.names(trash).await {
            Err((NOT_FOUND, _)) => Ok(HashSet::new()),
            Err(e) => match self.names(&parent(trash)).await {
                Ok(names) if !names.contains(TRASH_DIR) => Ok(HashSet::new()),
                _ => Err(e),
            },
            r => r,
        }
    }

    /// Moves an item into the trash folder of its folder, named `own`, or "own (2)"… if taken.
    pub async fn to_trash_folder(&self, path: &str, own: &str) -> Result<(), Error> {
        // A phone's trash found empty and going waits for this one (`remove_empty_dir`, F.2).
        #[cfg(test)]
        if matches!(self, Store::Mtp(phone) if phone.trash_turn.try_lock().is_err()) {
            crate::source::TRASH_WAITS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let _trash = match self { Store::Mtp(phone) => Some(phone.trash_turn.lock().await), _ => None };
        let dir = parent(path);
        let trash = format!("{dir}{TRASH_DIR}/");
        let mut taken = self.trash_names(&trash).await?;
        // On a phone the item is renamed before being moved: free in its folder too, apart from itself.
        if let Store::Mtp(_) = self {
            taken.extend(self.names(&dir).await?.into_iter().filter(|n| n != name(path)));
            // A new name (the original of a "Save", whose name its new version holds) is given
            // once inside the trash, where only the trash counts: not "name (2)" for nothing.
            if own != name(path) {
                let inside = self.move_into(path, &trash, &self.free_name(&taken, name(path))).await?;
                // Its own name there is free for it: "a (2).CR2" for the pair, not "a (2) (2).CR2".
                let mut there = self.names(&trash).await?;
                there.remove(name(&inside));
                let wanted = self.free_name(&there, own);
                if wanted == name(&inside) {
                    return Ok(());
                }
                return self.rename(&inside, &wanted).await.map(|_| ());
            }
        }
        self.move_into(path, &trash, &self.free_name(&taken, own)).await.map(|_| ())
    }

    /// Puts an item of a trash folder back in the folder containing the trash. With a name
    /// already there: `Conflict::Ask` gives `error-exists` with the name as it is there (the app asks
    /// what to do), the others
    /// replace (files), keep both ("name (2)") or merge (folders: their contents, keeping both
    /// files with the same name). Returns the path where it went.
    pub async fn restore(&self, path: &str, conflict: Conflict) -> Result<String, Error> {
        let taken = self.names(&restore_place(path).0).await?;
        self.restore_among(path, conflict, taken).await
    }

    /// `restore`, with `taken` the names in the folder it goes back to, read by the caller. A name
    /// that listing leaves out is taken too (`Store::unlisted`, #459).
    pub async fn restore_among(&self, path: &str, conflict: Conflict, mut taken: HashSet<String>) -> Result<String, Error> {
        let trash = parent(path);
        let (dest, own) = restore_place(path);
        let slash = if path.ends_with('/') { "/" } else { "" };
        // "a.jpg" next to "A.JPG" is asked about too: where they are one file the move replaced it.
        if !is_taken(&taken, own) {
            if !self.unlisted(&format!("{dest}{own}{slash}")).await {
                return self.put_back(path, &dest, own).await;
            }
            taken.insert(own.to_string());
        }
        // The item the question names, as it is there: Replace and Merge go onto it, under its
        // name, as a paste does (#434, #433); "a.jpg" was deleted where "A.JPG" is.
        let there = taken_as(&taken, own).unwrap_or(own).to_string();
        match conflict {
            Conflict::Ask => Err(("error-exists", there)),
            Conflict::KeepBoth => {
                let mut all = taken;
                all.extend(self.names(&trash).await?.into_iter().filter(|n| n != own));
                let mut free = self.free_name(&all, own);
                for _ in 0..UNLISTED_TRIES {
                    if !self.unlisted(&format!("{dest}{free}{slash}")).await {
                        break;
                    }
                    all.insert(free);
                    free = self.free_name(&all, own);
                }
                self.put_back(path, &dest, &free).await
            }
            Conflict::Replace => {
                // Deleted only once the item is back (D320).
                let in_way = vec![format!("{dest}{there}")];
                crate::restore_over::put(self, &dest, in_way, &[(path, there)], &taken).await.map(|to| to.concat())
            }
            Conflict::Merge => {
                let target = format!("{dest}{there}/");
                Box::pin(self.merge(path, &target)).await?;
                Ok(target)
            }
        }
    }

    /// An item back from the trash as `dest/name`: a plain rename when it already lies in `dest`
    /// (Android's trashed files stay in their folder). Moving an object into the folder it is in
    /// made the POCO X7 Pro answer `GeneralError` after the rename had already happened (2026-10-28).
    pub(crate) async fn put_back(&self, path: &str, dest: &str, name: &str) -> Result<String, Error> {
        if parent(path) == dest { self.rename(path, name).await } else { self.move_into(path, dest, name).await }
    }

    /// Moves the contents of folder `from` into folder `to`: folders on both sides merge, files
    /// on both sides are both kept, a photo with its sidecars (`sidecar_follow::new_pair_names`).
    /// Then `from` goes, only if still empty (`remove_empty_dir`),
    /// never whole: something put in it meanwhile went for good with it (audit 6/12, F.6, as
    /// F.2); it stays in the trash with that, said only in the log. Each folder is read once
    /// (audit 2.25): a name given on the way is remembered with the names of both.
    async fn merge(&self, from: &str, to: &str) -> Result<(), Error> {
        let present: HashMap<String, bool> = self.entries(to).await?.into_iter().collect();
        let items = self.children(from).await?;
        let mut taken: HashSet<String> = present.keys().cloned().chain(items.iter().map(|p| name(p).to_string())).collect();
        // A photo and its sidecars keep both together (TD13).
        let files: HashSet<String> = items.iter().filter(|p| !p.ends_with('/')).map(|p| name(p).to_string()).collect();
        let pairs = crate::sidecar_follow::new_pair_names(self, (from, self.count()), &files, &mut present.keys().cloned().collect()).await;
        taken.extend(pairs.values().cloned());
        for src in items {
            let (child, is_dir) = (name(&src).to_string(), src.ends_with('/'));
            if let Some(new) = pairs.get(&child).filter(|_| !is_dir) {
                self.move_into(&src, to, new).await?;
                continue;
            }
            match present.get(&child) {
                // Not there with other capitals either, or the move would replace it (`is_taken`).
                None if !present.keys().any(|n| same_name(n, &child)) => self.move_into(&src, to, &child).await.map(|_| ())?,
                Some(true) if is_dir => Box::pin(self.merge(&src, &format!("{to}{child}/"))).await?,
                _ => {
                    let free = self.free_name(&taken, &child);
                    self.move_into(&src, to, &free).await?;
                    taken.insert(free);
                }
            }
        }
        #[cfg(test)]
        crate::source::removing();
        if let Err(e) = self.remove_empty_dir(from).await {
            log!("restore: {from:?} kept in the trash: {e:?}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendal::{services, Operator};

    /// The hidden names of a save fit on every disk: a name too long is cut and hashed, and the
    /// folder's listing still finds its image. What a save or a paste cut short left is tidied:
    /// a new file next to its image goes; a new file alone (a phone, between the deletion of the
    /// original and the rename) takes the name; an original whose name is free gets it back. The one
    /// next to its image stays here, the Options not told (`save_left`, with its own tests).
    #[test]
    fn hidden_names_and_recover() {
        assert_eq!(save_names("d/a.jpg"), ("d/.a.jpg.eyecansee-new".into(), "d/.a.jpg.eyecansee-old".into()));
        assert_eq!(saved_image(".a.jpg.eyecansee-new"), "a.jpg");
        let long = format!("{}.jpg", "é".repeat(124));
        let (new, old) = save_names(&format!("d/{long}"));
        let (new, old) = (name(&new).to_string(), name(&old).to_string());
        assert!(new.len() <= HIDDEN_MAX && old.len() <= HIDDEN_MAX && leftover(&new) && leftover(&old), "{new}");
        assert!(long.starts_with(saved_image(&new)) && saved_image(&new).len() > 200);
        assert_eq!(owner("d/", &new, &HashSet::from([long.clone()])), Some(long.clone()));
        assert_eq!(owner("d/", &new, &HashSet::new()), None);
        // Cut by a version up to 0.79.0, at 255 bytes: its image is still found.
        let ascii = format!("{}.jpg", "a".repeat(246));
        let before = hidden_in(NAME_MAX, &ascii, OLD);
        assert_eq!((before.len(), save_names(&ascii).1.len()), (255, 254));
        assert_eq!(owner("d/", &before, &HashSet::from([ascii.clone()])), Some(ascii));
        // At most 254, all that a phone takes; those left by 0.79.0, of 255, are told too (NOM255).
        for (own, max) in [("n".repeat(240), HIDDEN_MAX), (long.clone(), NAME_MAX), ("n".repeat(250), NAME_MAX)] {
            assert!(hidden(&own, NEW).len() <= mtp_rs::mtp::MAX_NAME_UNITS, "{own}");
            assert_eq!(owner("d/", &hidden_in(max, &own, NEW), &[own.clone()].into()), Some(own));
        }

        // In a folder of its own, as `recover_leftovers`: `SAVING` is shared by the tests running in
        // parallel and holds paths without their store, and `long_name_replaced` saves the same
        // long name at the root of its own folder: listed at the root, the cut new file was left
        // alone whenever that save was running (failed once in a full run, 2026-11-14).
        let root = std::env::temp_dir().join(format!("eyecansee-hidden-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("hidden-names");
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, b: &[u8]| std::fs::write(dir.join(n), b).unwrap();
        w(&long, b"image");
        w(&new, b"half");
        w(&old, b"original");
        w(".b.jpg.eyecansee-new", b"whole");
        w("c.jpg", b"c");
        w(".c.jpg.eyecansee-new", b"half");
        w(".d.jpg.eyecansee-old", b"d");
        w(".e.jpg.eyecansee-new", b"half");
        w(".e.jpg.eyecansee-old", b"e");
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        rt_list(&op, "hidden-names/");
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut want = vec![old.clone(), "b.jpg".into(), "c.jpg".into(), "d.jpg".into(), "e.jpg".into(), long.clone()];
        want.sort();
        assert_eq!(left, want);
        assert_eq!(std::fs::read(dir.join("b.jpg")).unwrap(), b"whole");
        assert_eq!(std::fs::read(dir.join("e.jpg")).unwrap(), b"e");
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn rt_list(op: &Store, dir: &str) {
        tokio::runtime::Runtime::new().unwrap().block_on(op.list(dir)).unwrap();
    }

    /// Android's trash: hidden ".trashed-<seconds>-<name>" files, shown in the folder's trash
    /// and put back by renaming.
    #[test]
    fn android_trash() {
        assert_eq!(android_trashed(".trashed-1794410026-IMG_1.jpg"), Some("IMG_1.jpg"));
        assert_eq!(android_trashed(".trashed-1794410026-clip.mp4"), Some("clip.mp4"));
        assert_eq!(android_trashed(".trashed-1794410026-notes.txt"), None);
        assert_eq!(android_trashed(".trashed-x-IMG_1.jpg"), None);
        assert_eq!(android_trashed("IMG_1.jpg"), None);
        assert!(in_trash("photos/.trashed-1-a.jpg"));
        assert_eq!(shown("photos/.trashed-1-a.jpg"), "a.jpg");
        assert_eq!(shown("photos/a.jpg"), "a.jpg");
        assert_eq!(listed_in("photos/.trashed-1-a.jpg"), format!("photos/{TRASH_DIR}/"));
        assert_eq!(listed_in("photos/a.jpg"), "photos/");
        assert_eq!(restore_place("photos/.trashed-1-a.jpg"), ("photos/".to_string(), "a.jpg"));
        assert_eq!(restore_place(&format!("photos/{TRASH_DIR}/a.jpg")), ("photos/".to_string(), "a.jpg"));

        let dir = std::env::temp_dir().join(format!("eyecansee-android-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("photos")).unwrap();
        std::fs::write(dir.join("photos/.trashed-1-a.jpg"), b"x").unwrap();
        std::fs::write(dir.join("photos/b.jpg"), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let t = format!("photos/{TRASH_DIR}/");
        // The folder: one image, a trash although no trash folder exists.
        let l = rt.block_on(op.list("photos/")).unwrap();
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["photos/b.jpg"]);
        assert_eq!(l.trash.as_deref(), Some(t.as_str()));
        // The trash: the Android file; Restore all sees it; back by renaming.
        let l = rt.block_on(op.list(&t)).unwrap();
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["photos/.trashed-1-a.jpg"]);
        assert_eq!(rt.block_on(op.children(&t)).unwrap(), ["photos/.trashed-1-a.jpg"]);
        assert_eq!(rt.block_on(op.restore("photos/.trashed-1-a.jpg", Conflict::Ask)).unwrap(), "photos/a.jpg");
        assert!(dir.join("photos/a.jpg").exists() && !dir.join("photos/.trashed-1-a.jpg").exists());
        // Taken name: kept both.
        std::fs::write(dir.join("photos/.trashed-2-a.jpg"), b"y").unwrap();
        assert_eq!(rt.block_on(op.restore("photos/.trashed-2-a.jpg", Conflict::Ask)).unwrap_err().0, "error-exists");
        assert_eq!(rt.block_on(op.restore("photos/.trashed-2-a.jpg", Conflict::KeepBoth)).unwrap(), "photos/a (2).jpg");
        // No Android files left and an empty trash folder: no trash shown.
        std::fs::create_dir_all(dir.join(&t)).unwrap();
        assert_eq!(rt.block_on(op.list("photos/")).unwrap().trash, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Prova W5 (RN): with the names compared without capitals (Q45), "a.jpg" put back next to
    /// "A.JPG" is asked about; the question names the item that is there, "A.JPG", not the one
    /// coming back. The same for Android's trashed files.
    #[test]
    fn a_taken_name_is_told_as_it_is_there() {
        let dir = std::env::temp_dir().join(format!("eyecansee-restore-case-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let taken: HashSet<String> = ["A.JPG", "a.JPG", "b.png"].map(String::from).into();
        let ask = |path: &str| rt.block_on(op.restore_among(path, Conflict::Ask, taken.clone()));
        assert_eq!(ask(&format!("p/{TRASH_DIR}/b.png")), Err(("error-exists", "b.png".to_string())), "the same name");
        let other = ask(&format!("p/{TRASH_DIR}/B.PNG"));
        assert_eq!(other, Err(("error-exists", "b.png".to_string())), "other capitals");
        let android = ask("p/.trashed-1700000000-B.png");
        assert_eq!(android, Err(("error-exists", "b.png".to_string())), "Android's trashed file");
        // Two names there with other capitals: the first in the order of the names, always the same.
        assert_eq!(ask(&format!("p/{TRASH_DIR}/a.jpg")), Err(("error-exists", "A.JPG".to_string())));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn free_names() {
        let taken: HashSet<String> = ["a.jpg", "a (2).jpg", "dir", ".hidden"].map(String::from).into();
        assert_eq!(free_name(&taken, "b.jpg"), "b.jpg");
        assert_eq!(free_name(&taken, "a.jpg"), "a (3).jpg");
        assert_eq!(free_name(&taken, "dir"), "dir (2)");
        assert_eq!(free_name(&taken, ".hidden"), ".hidden (2)");
        // Upper and lower case are the same name (Windows, FAT, phones): never over the original.
        let camera: HashSet<String> = ["DSC_0001.JPG", "dsc_0001 (2).jpg", "Àbc.png"].into_iter().map(String::from).collect();
        assert_eq!(free_name(&camera, "DSC_0001.jpg"), "DSC_0001 (3).jpg");
        assert_eq!(free_name(&camera, "àBC.PNG"), "àBC (2).PNG");
        assert_eq!(free_name(&camera, "DSC_0002.jpg"), "DSC_0002.jpg");
    }

    /// NOM255: a name with no room for the number is cut before its extension, at a whole character,
    /// and stays free.
    #[test]
    fn free_names_that_disks_take() {
        let again = |own: &str| free_name(&[own.to_string()].into(), own);
        let own = format!("{}.jpg", "n".repeat(251));
        let first = format!("{} (2).jpg", "n".repeat(247));
        assert_eq!(again(&own), first);
        // Room for one more digit only by cutting one more character.
        let taken: HashSet<String> = (2..10).map(|n| format!("{} ({n}).jpg", "n".repeat(247))).chain([own.clone()]).collect();
        assert_eq!(free_name(&taken, &own), format!("{} (10).jpg", "n".repeat(246)));
        // Just enough room: nothing cut.
        assert_eq!(again(&format!("{}.jpg", "n".repeat(247))), first);
        // Longer than 255 bytes: from a disk that counts UTF-16 units, where it fits whole.
        assert_eq!(again(&format!("{}.jpg", "写".repeat(100))), format!("{} (2).jpg", "写".repeat(100)));
        assert_eq!(again(&format!("{}.jpg", "写".repeat(251))), format!("{} (2).jpg", "写".repeat(247)));
        // No extension, and one that leaves no room.
        assert_eq!(again(&"n".repeat(255)), format!("{} (2)", "n".repeat(251)));
        assert_eq!(again(&format!("a.{}", "n".repeat(253))), format!("a.{} (2)", "n".repeat(249)));
        // The names of the sidecars, longer than the photo's.
        let photo = format!("{}.CR2", "n".repeat(247));
        let sides = [format!("{photo}.xmp"), format!("{}.xmp", "n".repeat(247))];
        assert_eq!(crate::sidecar::free_pair(Count::HERE, |n| n == photo, &photo, &sides), format!("{} (2).CR2", "n".repeat(243)));
    }

    /// D343: cut by whole characters: a letter with the accent after it (names from a Mac), an emoji of
    /// one or of several signs, a flag.
    #[test]
    fn free_names_are_cut_at_whole_characters() {
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        for last in ["\u{e8}", "e\u{301}", "\u{1f600}", "\u{1f44d}\u{1f3fd}", "\u{2764}\u{fe0f}", "\u{1f1ee}\u{1f1f9}", family] {
            for count in [Count::Bytes, Count::Units] {
                let long = if count == Count::Bytes { last.len() } else { last.encode_utf16().count() };
                // Room for all of `last` but its end once the number is there.
                let start = "n".repeat(NAME_MAX - 8 - long + 1);
                let own = format!("{start}{last}.jpg");
                assert_eq!(free_name_by(count, |n| n == own, &own), format!("{start} (2).jpg"), "{last:?} {count:?}");
                let own = format!("{}{last}.jpg", &start[1..]);
                assert_eq!(free_name_by(count, |n| n == own, &own), format!("{}{last} (2).jpg", &start[1..]), "{last:?} {count:?}");
            }
        }
    }

    /// D343: as long as the place where it goes lets it be: a phone counts UTF-16 units, as Windows; a
    /// server does not say, and gets 255 bytes at most.
    #[test]
    fn free_names_are_as_long_as_the_place_takes() {
        let own = format!("{}.jpg", "\u{e8}".repeat(125));
        let (whole, cut) = (format!("{} (2).jpg", "\u{e8}".repeat(125)), format!("{} (2).jpg", "\u{e8}".repeat(123)));
        let taken: HashSet<String> = [own.clone()].into();
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-made-up")));
        let ftp = Store::Ftp(crate::ftp::Server::shared(crate::ftp::tests::fake::start().0));
        let disk = Store::Dal(Operator::new(services::Fs::default().root("/")).unwrap());
        assert_eq!([phone.free_name(&taken, &own), ftp.free_name(&taken, &own)], [whole.clone(), cut.clone()]);
        assert_eq!(disk.free_name(&taken, &own), if cfg!(windows) { whole } else { cut });
        let own = format!("{}.jpg", "n".repeat(250));
        assert_eq!(phone.free_name(&[own.clone()].into(), &own).len(), 254);
    }

    /// What an interrupted "Save" left is tidied up when the folder is read: an original alone
    /// takes its name back, a new file goes; the files of a save still running stay, and here an
    /// original next to its new version too: the app has not said where it goes (`save_left`).
    ///
    /// `SAVING` is shared by the tests running in parallel and holds paths without their store: a
    /// folder no other test uses, or their "p/a.jpg" being saved would keep ".a.jpg.eyecansee-old".
    #[test]
    fn recover_leftovers() {
        let dir = std::env::temp_dir().join(format!("eyecansee-recover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("recover");
        std::fs::create_dir_all(&p).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        std::fs::write(p.join(".a.jpg.eyecansee-old"), b"a").unwrap();
        std::fs::write(p.join("b.jpg"), b"b").unwrap();
        std::fs::write(p.join(".b.jpg.eyecansee-new"), b"half").unwrap();
        std::fs::write(p.join("c.jpg"), b"c").unwrap();
        std::fs::write(p.join(".c.jpg.eyecansee-old"), b"c old").unwrap();
        std::fs::write(p.join(".d.jpg.eyecansee-new"), b"writing").unwrap();
        SAVING.lock().unwrap().insert("recover/d.jpg".into());
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("recover/")).unwrap();
        SAVING.lock().unwrap().remove("recover/d.jpg");
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["recover/a.jpg", "recover/b.jpg", "recover/c.jpg"]);
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"a");
        assert!(!p.join(".b.jpg.eyecansee-new").exists() && !p.join(".a.jpg.eyecansee-old").exists());
        assert!(p.join(".c.jpg.eyecansee-old").exists() && p.join(".d.jpg.eyecansee-new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 2.29 (h): a save's new file on a server is taken for a rest only once it has stayed
    /// the same for `QUIET` by this computer's clock, whatever its date says: the server's clock
    /// three hours behind or a day ahead, a LIST date in the server's own time zone.
    #[test]
    fn new_file_on_a_server_settles_by_this_computers_clock() {
        let mut seen = BTreeMap::new();
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let file = |size, modified: &str| File { path: "shared/.a.jpg.eyecansee-new".into(), size, modified: modified.into() };
        for modified in [(jiff::Timestamp::now() - jiff::SignedDuration::from_hours(3)).as_second().to_string(), (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24)).as_second().to_string(), String::new()] {
            let key = format!("server {modified}");
            assert!(!settled(&mut seen, &key, &file(10, &modified), at(0)), "{modified}: first seen");
            assert!(!settled(&mut seen, &key, &file(10, &modified), at(60)), "{modified}: a minute later");
            // Still growing: seen anew.
            assert!(!settled(&mut seen, &key, &file(20, &modified), at(301)), "{modified}: grown");
            assert!(!settled(&mut seen, &key, &file(20, &modified), at(500)), "{modified}: grown, not yet quiet");
            assert!(settled(&mut seen, &key, &file(20, &modified), at(601)), "{modified}: quiet for five minutes");
        }
        // Seen first more than a day before, still the same: settled, not forgotten.
        assert!(!settled(&mut seen, "old", &file(5, "x"), at(0)));
        assert!(settled(&mut seen, "old", &file(5, "x"), at(2 * 86400)));
        // Another date, same size: changed.
        assert!(!settled(&mut seen, "k", &file(1, "1795516205"), at(0)));
        assert!(!settled(&mut seen, "k", &file(1, "1795516265"), at(400)));
    }

    /// Audit F.10 of 27/11 (rest of #339): a share of the network mounted as a folder or a drive
    /// (SMB, NFS, sshfs) is a disk to EyeCanSee, where a save's new file was taken at once for the
    /// rest of a save cut short and tidied: another computer saving there failed. There it waits
    /// as on a server; on a disk of this computer it does not.
    #[test]
    fn a_new_file_on_a_share_waits_as_on_a_server() {
        let dir = std::env::temp_dir();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let file = File { path: "shared/.a.jpg.eyecansee-new".into(), size: 10, modified: "then".into() };
        assert_eq!(op.shared_key(&file, |_| false), None, "a disk of this computer");
        let key = op.shared_key(&file, |p| p.ends_with("shared/.a.jpg.eyecansee-new"));
        assert!(key.as_deref().is_some_and(|k| k.ends_with(".a.jpg.eyecansee-new") && k.contains("shared")), "a share of the network: taken at once ({key:?})");
    }

    /// What a paste cut short left (issue #91): a file put aside alone takes its name back; with
    /// the new file and a save's older original beside it, the file put aside gets the name, the
    /// new file goes and the save's original stays hidden (`save_left`: a paste's own original was
    /// there); one next to its image is seen as "c (2).jpg" (D328).
    #[test]
    fn recover_set_aside() {
        let dir = std::env::temp_dir().join(format!("eyecansee-recover-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("aside");
        std::fs::create_dir_all(&p).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        assert_eq!(aside_name("aside/a.jpg"), "aside/.a.jpg.eyecansee-aside");
        assert!(leftover(".a.jpg.eyecansee-aside"));
        assert_eq!(saved_image(".a.jpg.eyecansee-aside"), "a.jpg");
        for (f, data) in [
            (".a.jpg.eyecansee-aside", "a"),
            (".b.jpg.eyecansee-aside", "b"),
            (".b.jpg.eyecansee-new", "b pasted"),
            (".b.jpg.eyecansee-old", "b saved before"),
            ("c.jpg", "c pasted"),
            (".c.jpg.eyecansee-aside", "c"),
        ] {
            std::fs::write(p.join(f), data).unwrap();
        }
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("aside/")).unwrap();
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["aside/a.jpg", "aside/b.jpg", "aside/c.jpg", "aside/c (2).jpg"]);
        let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap();
        assert_eq!((read("a.jpg"), read("b.jpg"), read("c.jpg")), ("a".into(), "b".into(), "c pasted".into()));
        let mut left: Vec<String> = std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, [".b.jpg.eyecansee-old", "a.jpg", "b.jpg", "c (2).jpg", "c.jpg"]);
        assert_eq!((read(".b.jpg.eyecansee-old"), read("c (2).jpg")), ("b saved before".into(), "c".into()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit F.7 of 27/11: a move stopped between the two renames of `originals::not_the_same` (a
    /// phone unplugged, the program closed) left the original under its hidden name, which nothing
    /// put back: the photo was not seen any more. The folder's listing gives it its name back when
    /// that is free; next to an item of that name it stays.
    #[test]
    fn recover_put_aside_by_a_move() {
        let dir = std::env::temp_dir().join(format!("eyecansee-recover-moving-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("moving");
        std::fs::create_dir_all(&p).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        for (f, data) in [(".a.jpg.eyecansee-moving", "a"), ("b.jpg", "b there"), (".b.jpg.eyecansee-moving", "b")] {
            std::fs::write(p.join(f), data).unwrap();
        }
        // A folder put aside the same way.
        std::fs::create_dir_all(p.join(".album.eyecansee-moving")).unwrap();
        std::fs::write(p.join(".album.eyecansee-moving/c.jpg"), b"c").unwrap();
        assert_eq!(name(&moving_name("moving/a.jpg")), ".a.jpg.eyecansee-moving");
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("moving/")).unwrap();
        let files: Vec<String> = l.files.iter().map(|f| f.path.clone()).collect();
        let a = std::fs::read_to_string(p.join("a.jpg")).ok();
        let b_aside = p.join(".b.jpg.eyecansee-moving").exists();
        let album = p.join("album/c.jpg").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(files, ["moving/a.jpg", "moving/b.jpg"], "the original put aside by a move is not seen");
        assert_eq!(a.as_deref(), Some("a"));
        assert!(b_aside, "the original put aside went, its name taken");
        assert!(album, "the folder put aside by a move is not back");
    }

    /// A copy in place of a file with two names (hard links) cut short: the new file, whole, is
    /// copied into the cut image again and both names see it; one whose copy had finished goes;
    /// one whose image is gone takes its name. Nothing hidden is left.
    #[cfg(unix)]
    #[test]
    fn recover_copy_in_place() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-recover-inplace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("inplace");
        std::fs::create_dir_all(&p).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        assert_eq!(in_place_name("inplace/a.jpg"), "inplace/.a.jpg.eyecansee-inplace");
        std::fs::write(p.join("a.jpg"), b"the new co").unwrap();
        std::fs::hard_link(p.join("a.jpg"), p.join("b.jpg")).unwrap();
        std::fs::write(p.join(".a.jpg.eyecansee-inplace"), b"the new content").unwrap();
        std::fs::write(p.join("c.jpg"), b"done").unwrap();
        std::fs::write(p.join(".c.jpg.eyecansee-inplace"), b"done").unwrap();
        std::fs::write(p.join(".d.jpg.eyecansee-inplace"), b"d new").unwrap();
        let ino = std::fs::metadata(p.join("a.jpg")).unwrap().ino();
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("inplace/")).unwrap();
        let files: Vec<&str> = l.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["inplace/a.jpg", "inplace/b.jpg", "inplace/c.jpg", "inplace/d.jpg"]);
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"the new content");
        assert_eq!(std::fs::read(p.join("b.jpg")).unwrap(), b"the new content");
        assert_eq!(std::fs::metadata(p.join("b.jpg")).unwrap().ino(), ino);
        assert_eq!(std::fs::metadata(p.join("a.jpg")).unwrap().ino(), ino);
        assert_eq!(std::fs::read(p.join("c.jpg")).unwrap(), b"done");
        assert_eq!(std::fs::read(p.join("d.jpg")).unwrap(), b"d new");
        let mut left: Vec<String> = std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 2.23 (b): a trash folder that cannot be listed (here: no permission to read it, but to
    /// write into it, Linux) is not taken for an empty one: the deletion stops, and the file of the
    /// same name already in the trash is not replaced. One that is not there is empty.
    #[cfg(unix)]
    #[test]
    fn audit_2_23_trash_not_listed_is_not_empty() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("eyecansee-trash-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let trash = root.join("d").join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::write(trash.join("a.jpg"), b"deleted before").unwrap();
        std::fs::write(root.join("d/a.jpg"), b"deleted now").unwrap();
        std::fs::write(root.join("e.jpg"), b"no trash here").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o300)).unwrap();
        // As root every folder can be read: nothing to try.
        let readable = std::fs::read_dir(&trash).is_ok();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = (!readable).then(|| rt.block_on(op.delete("d/a.jpg", Deletion::TrashFolder)));
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
        let before = std::fs::read(trash.join("a.jpg")).unwrap();
        let first = rt.block_on(op.delete("e.jpg", Deletion::TrashFolder));
        let first_in = std::fs::read(root.join(TRASH_DIR).join("e.jpg")).ok();
        let _ = std::fs::remove_dir_all(&root);
        if let Some(r) = r {
            assert!(r.is_err(), "the trash taken for empty: {r:?}");
            assert_eq!(before, b"deleted before", "the file in the trash was replaced");
        }
        assert_eq!((first, first_in.as_deref()), (Ok(()), Some(&b"no trash here"[..])));
    }

    /// Audit 2.25: Restore all and a merge asked "is it a folder?" of every name (on a phone a
    /// listing of the whole folder each time) and read both folders again for every file whose
    /// name was taken. The trash and the two folders of a merge are read once each.
    #[test]
    fn audit_2_25_restore_all_and_merge_read_each_folder_once() {
        use crate::source::{DIRS_ASKED, FOLDERS_READ};
        let dir = std::env::temp_dir().join(format!("eyecansee-2-25-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("d").join(TRASH_DIR);
        std::fs::create_dir_all(trash.join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("d/sub")).unwrap();
        for i in 0..5 {
            std::fs::write(trash.join(format!("f{i}.jpg")), b"f").unwrap();
        }
        for i in 0..4 {
            std::fs::write(trash.join(format!("sub/s{i}.jpg")), b"trashed").unwrap();
            std::fs::write(dir.join(format!("d/sub/s{i}.jpg")), b"there").unwrap();
        }
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let counted = |f: &mut dyn FnMut()| {
            FOLDERS_READ.with(|n| n.set(0));
            DIRS_ASKED.with(|n| n.set(0));
            f();
            (FOLDERS_READ.with(|n| n.get()), DIRS_ASKED.with(|n| n.get()))
        };
        let t = format!("d/{TRASH_DIR}/");
        let mut items = Vec::new();
        let all = counted(&mut || items = rt.block_on(op.children(&t)).unwrap());
        items.sort();
        assert_eq!(items.len(), 6);
        assert_eq!(items[5], format!("{t}sub/"));
        let merge = counted(&mut || assert_eq!(rt.block_on(op.restore(&format!("{t}sub/"), Conflict::Merge)).unwrap(), "d/sub/"));
        let mut there: Vec<String> = std::fs::read_dir(dir.join("d/sub")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        there.sort();
        assert_eq!(there, ["s0 (2).jpg", "s0.jpg", "s1 (2).jpg", "s1.jpg", "s2 (2).jpg", "s2.jpg", "s3 (2).jpg", "s3.jpg"]);
        // (folders read, "is it a folder?"): Restore all lists the trash; the merge reads the
        // folder it goes back to (`restore`), then the two folders it merges.
        assert_eq!([all, merge], [(1, 0), (3, 0)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 6/12, F.6 (as F.2): a folder of the trash put back by merging it into the one there
    /// was then deleted whole, "now empty": a file put in it meanwhile went for good with it. It
    /// goes only if still empty; otherwise it stays in the trash with that file, and the merge of
    /// what it held is done.
    #[test]
    fn f6_a_file_that_arrives_in_a_merged_folder_stays() {
        let dir = std::env::temp_dir().join(format!("eyecansee-f6-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("d").join(TRASH_DIR);
        std::fs::create_dir_all(trash.join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("d/sub")).unwrap();
        std::fs::write(trash.join("sub/a.jpg"), b"trashed").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let arrived = trash.join("sub/b.jpg");
        let put = arrived.clone();
        crate::source::REMOVING.with(|h| *h.borrow_mut() = Some(Box::new(move || std::fs::write(put, b"arrived meanwhile").unwrap())));
        let r = rt.block_on(op.restore(&format!("d/{TRASH_DIR}/sub/"), Conflict::Merge));
        let (kept, back) = (std::fs::read(&arrived).ok(), std::fs::read(dir.join("d/sub/a.jpg")).ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(kept.as_deref(), Some(&b"arrived meanwhile"[..]), "the file put in the folder of the trash stays");
        assert_eq!(back.as_deref(), Some(&b"trashed"[..]), "what the folder held is back");
        assert_eq!(r, Ok("d/sub/".to_string()), "the merge done, the folder left in the trash without an error");
    }

    /// TD13 (#24): a folder of the trash put back by merging it into the one there, its photos
    /// and their sidecars keeping both: a photo and its sidecars take one new name together
    /// ("a (2).CR2" with "a (2).CR2.xmp"), also when only a sidecar's name is taken there, and in
    /// the folder's own trash, merged into the one there. Each took a free name by itself before:
    /// "a.CR2.xmp" became "a.CR2 (2).xmp", no longer the sidecar of "a (2).CR2".
    #[test]
    fn td13_a_merge_keeps_the_sidecars_with_their_photo() {
        let dir = std::env::temp_dir().join(format!("eyecansee-td13-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |rel: &str, text: &str| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let t = format!("d/{TRASH_DIR}/sub");
        // "n": a pair in the way of nothing, which keeps its names; "s": two RAW photos sharing
        // "s.xmp", which take a new name together.
        let items = [("a.CR2", "raw"), ("a.CR2.xmp", "dt"), ("b.NEF", "raw b"), ("b.xmp", "lr b"), ("c.jpg", "jpg c"), ("n.CR2", "raw n"), ("n.CR2.xmp", "dt n"), ("s.CR2", "raw s"), ("s.NEF", "nef s"), ("s.xmp", "lr s")];
        for (name, text) in items {
            put(&format!("{t}/{name}"), text);
            put(&format!("{t}/{TRASH_DIR}/{name}"), text);
        }
        // Only the sidecar's name taken for "b": the photo's is free.
        for (name, text) in [("a.CR2", "there"), ("b.xmp", "there b"), ("s.CR2", "there s")] {
            put(&format!("d/sub/{name}"), text);
            put(&format!("d/sub/{TRASH_DIR}/{name}"), text);
        }
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = rt.block_on(op.restore(&format!("{t}/"), Conflict::Merge));
        let files = |rel: &str| {
            let mut v: Vec<(String, String)> = std::fs::read_dir(dir.join(rel)).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap())).collect();
            v.sort();
            v
        };
        let (back, trash) = (files("d/sub"), files(&format!("d/sub/{TRASH_DIR}")));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r, Ok("d/sub/".to_string()));
        let want: Vec<(String, String)> = [
            ("a (2).CR2", "raw"),
            ("a (2).CR2.xmp", "dt"),
            ("a.CR2", "there"),
            ("b (2).NEF", "raw b"),
            ("b (2).xmp", "lr b"),
            ("b.xmp", "there b"),
            ("c.jpg", "jpg c"),
            ("n.CR2", "raw n"),
            ("n.CR2.xmp", "dt n"),
            ("s (2).CR2", "raw s"),
            ("s (2).NEF", "nef s"),
            ("s (2).xmp", "lr s"),
            ("s.CR2", "there s"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        assert_eq!(back, want, "the merged folder");
        assert_eq!(trash, want, "its trash, merged into the one there");
    }

    /// 16/12, FTL (seen on FTP): a link to a folder chosen and deleted for good, as the grid shows
    /// it (a folder, path ending in "/"): the link goes, not what is in the folder it leads to.
    #[cfg(unix)]
    #[test]
    fn ftl_delete_for_good_of_a_link_to_a_folder() {
        let dir = std::env::temp_dir().join(format!("eyecansee-ftl-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("target/precious.jpg"), b"not a jpeg").unwrap();
        std::os::unix::fs::symlink("target", dir.join("link")).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(op.delete("link/", Deletion::Permanent));
        let kept = std::fs::read(dir.join("target/precious.jpg")).ok();
        let link = std::fs::symlink_metadata(dir.join("link")).is_ok();
        std::fs::remove_dir_all(&dir).unwrap();
        println!("delete of link/: {r:?}; link still there: {link}");
        assert_eq!(kept.as_deref(), Some(&b"not a jpeg"[..]), "the file where the link leads was deleted");
    }
}
