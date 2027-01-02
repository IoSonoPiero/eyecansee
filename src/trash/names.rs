//! The hidden names an image, or an item, has while it is saved, replaced, moved, pasted or encrypted,
//! and the item a hidden name belongs to. Split from `trash.rs` on 2026-12-25.

use std::collections::HashSet;

use super::NAME_MAX;
use crate::source::{name, parent, File, Store};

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
/// The ending of the second name of an original while it is copied (`copy_name`), before as many.
const COPY: &str = ".eyecansee-copy-";

/// The longest hidden name, in bytes: a phone takes and tells 254 UTF-16 units at most (MTP), and
/// refused the save over a file whose name has 240-254 characters (24/12). Up to 0.79.0 it was
/// `NAME_MAX`: a name cut then is still told (`is_hidden`).
pub(super) const HIDDEN_MAX: usize = mtp_rs::mtp::MAX_NAME_UNITS;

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
    let ext = ext.map(|e| format!(".{e}")).unwrap_or_default();
    format!("{}{}", parent(path), hidden(name(path), &format!("{PASTE}{:08x}{ext}", next())))
}

/// The number of the next `paste_name` or `copy_name`.
fn next() -> u32 {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: std::sync::LazyLock<AtomicU32> = std::sync::LazyLock::new(|| AtomicU32::new(RandomState::new().hash_one(std::process::id()) as u32));
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The hidden path the original `path` of a save is copied under, until the copy is whole and takes the
/// name of a second one of it, on a disk without hard links (`Store::link_or_copy`). Another each time,
/// as `paste_name`: two windows, or two computers, that save one photo never touch the copy of the
/// other, nor any item there. Unlike a paste's, one left by a crash goes (`Store::copy_left`).
pub(crate) fn copy_name(path: &str) -> String {
    format!("{}{}", parent(path), hidden(name(path), &format!("{COPY}{:08x}", next())))
}

/// The ending of `name` when it is one of `copy_name`.
pub(super) fn copy_end(name: &str) -> Option<&str> {
    let end = &name[name.starts_with('.').then(|| name.rfind(COPY)).flatten()?..];
    let digits = &end[COPY.len()..];
    (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then_some(end)
}

/// Whether `name` is one of `copy_name` for the item `own`, as this version makes them.
pub(super) fn copy_of(name: &str, own: &str) -> bool {
    copy_end(name).is_some_and(|end| hidden(own, end) == name)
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
/// The original of a save keeps a plain extension too, after the hash: with nothing left that tells
/// its photo it is seen again with it (`kept_name`).
pub(crate) fn hidden(own: &str, end: &str) -> String {
    let ext = plain_ext(own).filter(|_| end == OLD).map(|e| format!(".{e}")).unwrap_or_default();
    cut_to(HIDDEN_MAX, own, &ext, end)
}

/// Whether `left` is the hidden name of `own` that ends in `end`, also as they were (`hidden_in`).
fn is_hidden(left: &str, own: &str, end: &str) -> bool {
    hidden(own, end) == left || [HIDDEN_MAX, NAME_MAX].into_iter().any(|max| hidden_in(max, own, end) == left)
}

/// The hidden name of `own` that ends in `end` among `names`, also as they were (`is_hidden`).
pub(crate) fn hidden_there<'a>(names: &'a HashSet<String>, own: &str, end: &str) -> Option<&'a str> {
    names.iter().find(|n| n.ends_with(end) && is_hidden(n, own, end)).map(String::as_str)
}

/// Whether a job on `own` has something of it hidden among `names`.
pub(crate) fn any_hidden(names: &HashSet<String>, own: &str) -> bool {
    ENDS.iter().any(|end| hidden_there(names, own, end).is_some())
}

/// The names an original called `own` may be hidden under.
pub(crate) fn hidden_names(own: &str) -> Vec<String> {
    [OLD, ASIDE, MOVING].into_iter().map(|end| hidden(own, end)).collect()
}

/// `hidden` as it was, never with an extension: up to 0.79.0 of `NAME_MAX` bytes at most, then of
/// `HIDDEN_MAX`.
pub(crate) fn hidden_in(max: usize, own: &str, end: &str) -> String {
    cut_to(max, own, "", end)
}

fn cut_to(max: usize, own: &str, ext: &str, end: &str) -> String {
    let full = format!(".{own}{end}");
    if full.len() <= max {
        return full;
    }
    let tag = format!("~{:08x}{ext}", fnv(own));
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

/// Is this name one of `save_names`, or of `copy_name`?
pub fn leftover(name: &str) -> bool {
    name.starts_with('.') && ENDS.iter().any(|end| name.ends_with(end)) || copy_end(name).is_some()
}

/// The name between "." and the ending of a name of `save_names`, and whether it was cut
/// (`hidden`): then only the image's own name gives it back (`owner`).
pub(super) fn inner(name: &str) -> Option<(&str, bool)> {
    let n = name.strip_prefix('.')?;
    let n = ENDS.iter().find_map(|end| n.strip_suffix(end))?;
    Some((n, cut(name, n)))
}

/// Whether `n`, what a hidden `name` holds of the item's own, is only its beginning (`hidden`).
fn cut(name: &str, n: &str) -> bool {
    let tagged = |n: &str| n.rsplit_once('~').is_some_and(|(_, h)| h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    // The original of a save, with its extension: never in a name as long as up to 0.79.0.
    let before_ext = plain_ext(n).filter(|_| name.ends_with(OLD) && name.len() <= HIDDEN_MAX).map(|e| &n[..n.len() - e.len() - 1]);
    (tagged(n) || before_ext.is_some_and(tagged)) && name.len() + 3 >= HIDDEN_MAX
}

/// The name the original of a save is seen again by when nothing tells its photo's: what its cut
/// hidden name `name` holds, "beginning~1a2b3c4d.jpg", the beginning some letters shorter, so that
/// the hidden name of this one is whole, and never that of its photo. `None` for any other name, and
/// for one with no extension, as they all were up to 0.79.0: what kind of file it is is not known.
pub(super) fn kept_name(name: &str) -> Option<String> {
    let (n, true) = inner(name)? else { return None };
    plain_ext(n)?;
    let (start, tag) = n.split_at(n.rfind('~')?);
    Some(format!("{}{tag}", &start[..start.floor_char_boundary(start.len().saturating_sub(4))]))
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
/// `names` (and the images of `op` being saved there) that gives it.
pub(super) fn owner(op: &Store, dir: &str, own: &str, names: &HashSet<String>) -> Option<String> {
    let (n, cut) = inner(own)?;
    if !cut {
        return Some(n.to_string());
    }
    let end = ENDS.into_iter().find(|end| own.ends_with(end))?;
    names.iter().chain(&crate::save_lock::names_in(op, dir)).find(|n| is_hidden(own, n, end)).cloned()
}

impl Store {
    /// `owner`, with two more places to find a cut name in: the names the sidecars of the photos
    /// `names` would have, and those of the jobs of this computer cut short (`save_lock::left_name`).
    pub(super) fn owner(&self, dir: &str, own: &str, names: &HashSet<String>) -> Option<String> {
        owner(self, dir, own, names).or_else(|| {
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

/// Is the hidden file `file` of `dir` that of an image this process is saving (`save_lock::saving`)?
/// `Store::recover` leaves it alone, so a listing need not even look (audit 2.24).
pub(crate) fn being_saved(op: &Store, dir: &str, file: &File) -> bool {
    image_of(op, dir, file).is_some_and(|image| crate::save_lock::saving_now(op, &image))
}

/// The path of the image of `dir` whose save made the hidden file `file`; `None` for a cut name
/// that no save of this process tells (`owner`).
pub(crate) fn image_of(op: &Store, dir: &str, file: &File) -> Option<String> {
    owner(op, dir, name(&file.path), &HashSet::new()).map(|image| format!("{dir}{image}"))
}
