//! The tags of the original in a new MP4, MOV or M4A (#457). FFmpeg writes either the classic tags
//! (`udta/meta`, "mdir"), which Windows' File Explorer shows, or every tag as a QuickTime key
//! (`+use_metadata_tags`), never both. It writes the classic ones; those it left out, such as a
//! phone's (`com.android.*`, `com.apple.quicktime.*`), are added here as QuickTime keys
//! (`moov/meta`, "mdta"), as phones write them, and nothing is encoded again. The larger `moov`
//! moves what comes after it, so the chunk offsets in it change too.
//!
//! A tag FFmpeg wrote is not repeated among the keys: read from both places, FFmpeg 9 and the
//! players made with it show it twice ("title;title"). Without the interface.

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::mp4::find_in_file;
use crate::mp4_data::{content, kids, make, moov_of, replaced, table, u32_at, u64_at};

/// A tag as FFmpeg reads it: its name and its value.
type Tag = (String, String);

/// A QuickTime key: its name and the content of its `ilst` item, the `data` box with its type.
type Key = (Vec<u8>, Vec<u8>);

/// Tags of a file about itself, which FFmpeg writes anew into the new one: the original's say
/// nothing of it.
const OWN: [&str; 4] = ["major_brand", "minor_version", "compatible_brands", "encoder"];

/// The classic tags made of text: FFmpeg's names of them and their codes in `udta/meta/ilst`, for
/// the files FFmpeg makes without that box (MOV: QuickTime's own form alone, which File Explorer
/// does not show; 3GP: none of them).
const CLASSIC: [(&str, &[u8; 4]); 12] = [
    ("title", b"\xA9nam"),
    ("artist", b"\xA9ART"),
    ("album_artist", b"aART"),
    ("composer", b"\xA9wrt"),
    ("album", b"\xA9alb"),
    ("date", b"\xA9day"),
    ("comment", b"\xA9cmt"),
    ("genre", b"\xA9gen"),
    ("copyright", b"cprt"),
    ("grouping", b"\xA9grp"),
    ("description", b"desc"),
    ("synopsis", b"ldes"),
];

/// Bytes copied between two looks at Cancel.
const PIECE: u64 = 16 << 20;

/// Left free on the disk beyond the new file.
const MARGIN: u64 = 16 << 20;

/// The tags of `original` that `new`, made from it by FFmpeg (`program`), does not have, written
/// into `new`; `extra`: those added on the way (`-metadata`). The file is written beside `new` and
/// takes its place when whole: at any error `new` stays as FFmpeg made it. `false`: nothing to add.
pub(crate) fn keep(program: &Path, original: &Path, new: &Path, extra: &[Tag], cancel: &AtomicBool) -> std::io::Result<bool> {
    let wanted = merged(read_tags(program, original)?, extra);
    let raw = original_keys(original, extra);
    let made = read_tags(program, new)?;
    write(new, &wanted, raw, made, cancel)
}

/// The tags of a file as FFmpeg reads them.
fn read_tags(program: &Path, file: &Path) -> std::io::Result<Vec<Tag>> {
    let mut c = crate::ffmpeg::command(program);
    c.args(["-hide_banner", "-v", "error"]).args(crate::ffmpeg::input(&file.to_string_lossy()));
    let out = c.args(["-map_metadata", "0", "-map_chapters", "-1", "-f", "ffmetadata", "-"]).output()?;
    listed(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| Error::other(format!("the tags not read: {}", String::from_utf8_lossy(&out.stderr).trim())))
}

/// The tags of the whole file in FFmpeg's `ffmetadata` format. `None` for another text.
fn listed(text: &str) -> Option<Vec<Tag>> {
    let mut chars = text.strip_prefix(";FFMETADATA1\n")?.chars();
    let (mut tags, mut name, mut word) = (Vec::new(), None, String::new());
    while let Some(c) = chars.next() {
        match c {
            '\\' => word.extend(chars.next()),
            '=' if name.is_none() => name = Some(std::mem::take(&mut word)),
            '\n' => match name.take() {
                Some(name) => tags.push((name, std::mem::take(&mut word))),
                // "[STREAM]", "[CHAPTER]": no longer of the whole file.
                None if word.starts_with('[') => break,
                None => word.clear(),
            },
            c => word.push(c),
        }
    }
    Some(tags)
}

/// The value of the tag `name` (FFmpeg does not mind its capitals).
fn value<'a>(tags: &'a [Tag], name: &str) -> Option<&'a str> {
    tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// `tags` with those of `extra` in place of the ones of the same name.
fn merged(mut tags: Vec<Tag>, extra: &[Tag]) -> Vec<Tag> {
    tags.retain(|(k, _)| value(extra, k).is_none());
    tags.extend_from_slice(extra);
    tags
}

/// The QuickTime keys of the original, an MP4 or a MOV, as they are, with the types of their
/// values (a number stays a number), but those `extra` replaces. None of any other file.
fn original_keys(original: &Path, extra: &[Tag]) -> Vec<Key> {
    let moov = File::open(original).and_then(|mut f| moov_of(&mut f)).ok().flatten();
    let mut keys = moov.map(|(_, m)| keys_of(&m[8..])).unwrap_or_default();
    keys.retain(|(k, _)| value(extra, &String::from_utf8_lossy(k)).is_none());
    keys
}

/// The QuickTime keys in a `moov` (its content): in `moov/meta`, where phones write them, and in
/// `moov/udta/meta`, where FFmpeg does.
fn keys_of(moov: &[u8]) -> Vec<Key> {
    let places: [&[&[u8; 4]]; 2] = [&[b"meta"], &[b"udta", b"meta"]];
    places.iter().filter_map(|path| keys_in(content(moov, path)?)).flatten().collect()
}

/// The QuickTime keys of a `meta` (its content). `None` for one of another kind, or damaged.
fn keys_in(meta: &[u8]) -> Option<Vec<Key>> {
    // QuickTime's has no version and flags before its boxes, the standard's has.
    let meta = if content(meta, &[b"hdlr"]).is_some() { meta } else { meta.get(4..)? };
    if content(meta, &[b"hdlr"])?.get(8..12)? != b"mdta" {
        return None;
    }
    let mut names = Vec::new();
    let mut rest = content(meta, &[b"keys"])?.get(8..)?;
    while let Some(size) = u32_at(rest, 0) {
        let entry = rest.get(..size as usize).filter(|e| e.len() >= 8)?;
        names.push((&entry[4..8] == b"mdta").then(|| entry[8..].to_vec()));
        rest = &rest[size as usize..];
    }
    let mut keys = Vec::new();
    for (index, whole, header) in kids(content(meta, &[b"ilst"])?)? {
        let name = usize::try_from(u32::from_be_bytes(index)).ok().and_then(|i| names.get(i.checked_sub(1)?)?.clone());
        if let Some(name) = name.filter(|_| content(&whole[header..], &[b"data"]).is_some()) {
            keys.push((name, whole[header..].to_vec()));
        }
    }
    Some(keys)
}

/// The `data` box of a text.
fn text(value: &str) -> Option<Vec<u8>> {
    make(b"data", &[&1u32.to_be_bytes()[..], &[0; 4], value.as_bytes()].concat())
}

/// The keys to write: the tags `wanted` that the new file, whose tags are `made`, does not have or
/// has with another value (a place with fewer decimals), those of `raw` as they are there; then
/// the ones of `raw` FFmpeg cannot read.
fn keys_to_write(wanted: &[Tag], mut raw: Vec<Key>, made: &[Tag]) -> Option<Vec<Key>> {
    let own = |k: &str| OWN.iter().any(|o| o.eq_ignore_ascii_case(k));
    let mut keys: Vec<Key> = Vec::new();
    for (k, v) in wanted {
        let as_it_is = raw.iter().position(|(name, _)| name == k.as_bytes()).map(|i| raw.swap_remove(i));
        let date = k == "creation_time";
        // FFmpeg reads the place with the four decimals of its own box, the key may have more.
        let precise = as_it_is.as_ref().filter(|_| k == "location");
        let same = |m: &str| precise.map_or(m == v, |(_, item)| text(m).as_ref() == Some(item));
        // The date is in `mvhd`, written in another way; one read twice there ("a;b") is not.
        if own(k) || value(made, k).is_some_and(|m| date || same(m)) {
            continue;
        }
        keys.push(match as_it_is {
            Some(key) if !date => key,
            _ => (k.as_bytes().to_vec(), text(if date { crate::meta::first(v) } else { v })?),
        });
    }
    raw.retain(|(k, _)| std::str::from_utf8(k).is_ok_and(|k| !own(k) && value(wanted, k).is_none()));
    keys.extend(raw);
    Some(keys)
}

/// `moov/meta` with `keys`, in QuickTime's form as phones write it: exiftool does not read the
/// keys of one in the standard's form (with version and flags).
fn keys_box(keys: &[Key]) -> Option<Vec<u8>> {
    let (mut names, mut items) = ([0u32, u32::try_from(keys.len()).ok()?].map(u32::to_be_bytes).concat(), Vec::new());
    for (index, (name, item)) in (1u32..).zip(keys) {
        names.extend(make(b"mdta", name)?);
        items.extend(make(&index.to_be_bytes(), item)?);
    }
    let hdlr = make(b"hdlr", &[&[0; 8][..], b"mdta", &[0; 13]].concat())?;
    make(b"meta", &[hdlr, make(b"keys", &names)?, make(b"ilst", &items)?].concat())
}

/// `udta/meta` with the classic `tags`, as FFmpeg writes it into an MP4.
fn classic_box(tags: &[(&[u8; 4], &str)]) -> Option<Vec<u8>> {
    let mut items = Vec::new();
    for (code, v) in tags {
        items.extend(make(code, &text(v)?)?);
    }
    let hdlr = make(b"hdlr", &[&[0; 8][..], b"mdirappl", &[0; 9]].concat())?;
    make(b"meta", &[vec![0; 4], hdlr, make(b"ilst", &items)?].concat())
}

/// `moov` (its content) with `keys` before `udta` and `classic` first in it: of a tag that is in
/// two places FFmpeg shows the last, so its own stay the ones shown.
fn with_boxes(moov: &[u8], keys: &[u8], classic: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(moov.len() + keys.len() + classic.len() + 8);
    let mut left = Some((keys, classic));
    for (kind, whole, header) in kids(moov)? {
        match left.take_if(|_| &kind == b"udta") {
            Some((keys, classic)) => {
                out.extend_from_slice(keys);
                out.extend(make(b"udta", &[classic, &whole[header..]].concat())?);
            }
            None => out.extend_from_slice(whole),
        }
    }
    if let Some((keys, classic)) = left {
        out.extend_from_slice(keys);
        if !classic.is_empty() {
            out.extend(make(b"udta", classic)?);
        }
    }
    Some(out)
}

/// The sample table (`stbl`'s content) with the chunks from `end` on moved by `delta`: an `stco`
/// whose offsets no longer fit 32 bits becomes a `co64`. `None` for one that cannot be read, a
/// chunk inside `moov` (`at..end`), or offsets of another kind (encrypted samples).
fn moved_stbl(stbl: &[u8], (at, end): (u64, u64), delta: u64) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(stbl.len());
    for (kind, whole, header) in kids(stbl)? {
        let c = &whole[header..];
        let offsets: Vec<Option<u64>> = match &kind {
            b"stco" => table(c, 4)?.map(|e| u32_at(e, 0).map(u64::from)).collect(),
            b"co64" => table(c, 8)?.map(|e| u64_at(e, 0)).collect(),
            b"saio" => return None,
            _ => {
                out.extend_from_slice(whole);
                continue;
            }
        };
        let moved = |o: Option<u64>| match o? {
            o if o < at => Some(o),
            o if o < end => None,
            o => o.checked_add(delta),
        };
        let offsets = offsets.into_iter().map(moved).collect::<Option<Vec<u64>>>()?;
        let narrow: Option<Vec<[u8; 4]>> = if &kind == b"stco" { offsets.iter().map(|&o| u32::try_from(o).ok().map(u32::to_be_bytes)).collect() } else { None };
        let head = &c[..8]; // version, flags and count
        out.extend(match narrow {
            Some(o) => make(b"stco", &[head, o.as_flattened()].concat())?,
            None => make(b"co64", &[head, offsets.iter().map(|o| o.to_be_bytes()).collect::<Vec<_>>().as_flattened()].concat())?,
        });
    }
    make(b"stbl", &out)
}

/// `moov` (its content, larger than what is at `at..end` in the file) as a whole box, with the
/// chunks after it where they will be. An `stco` that becomes a `co64` makes it larger still.
fn placed(moov: &[u8], (at, end): (u64, u64)) -> Option<Vec<u8>> {
    let mut delta = 0;
    loop {
        let minf = |c: &[u8]| make(b"minf", &replaced(c, b"stbl", |c| moved_stbl(c, (at, end), delta))?);
        let trak = |c: &[u8]| make(b"trak", &replaced(c, b"mdia", |c| make(b"mdia", &replaced(c, b"minf", minf)?))?);
        let whole = make(b"moov", &replaced(moov, b"trak", trak)?)?;
        match (whole.len() as u64).checked_sub(end - at)? {
            grown if grown == delta => return Some(whole),
            grown if grown < delta => return None,
            grown => delta = grown,
        }
    }
}

/// The tags `wanted` that `file` lacks (`made`: those it has) written into it, `raw` being the
/// original's keys as they are. `false`: nothing to add, the file as it was.
fn write(file: &Path, wanted: &[Tag], raw: Vec<Key>, mut made: Vec<Tag>, cancel: &AtomicBool) -> std::io::Result<bool> {
    let unread = || Error::new(ErrorKind::InvalidData, "an index that cannot be made again");
    let mut f = File::open(file)?;
    let len = f.metadata()?.len();
    // Of a file in fragments, other boxes hold offsets too.
    for kind in [b"moof", b"mfra", b"meta"] {
        if find_in_file(&mut f, len, kind)?.is_some() {
            return Err(unread());
        }
    }
    let (at, old) = moov_of(&mut f)?.filter(|(_, m)| u32_at(m, 0).is_some_and(|size| size as usize == m.len())).ok_or_else(unread)?;
    let (moov, end) = (&old[8..], at + old.len() as u64);
    if content(moov, &[b"meta"]).or(content(moov, &[b"mvex"])).is_some() {
        return Err(unread());
    }
    let mut classic = Vec::new();
    if content(moov, &[b"udta", b"meta"]).is_none() {
        classic = CLASSIC.iter().filter_map(|&(name, code)| Some((name, code, value(wanted, name).filter(|v| !v.is_empty())?))).collect();
        made.retain(|(k, _)| !classic.iter().any(|(name, ..)| k.eq_ignore_ascii_case(name)));
        made.extend(classic.iter().map(|&(name, _, v)| (name.to_string(), v.to_string())));
    }
    let keys = keys_to_write(wanted, raw, &made).ok_or_else(unread)?;
    if keys.is_empty() && classic.is_empty() {
        return Ok(false);
    }
    let classic: Vec<_> = classic.into_iter().map(|(_, code, v)| (code, v)).collect();
    let part = |empty, made: Option<Vec<u8>>| if empty { Some(Vec::new()) } else { made };
    let boxes = part(keys.is_empty(), keys_box(&keys)).zip(part(classic.is_empty(), classic_box(&classic)));
    let moov = boxes.and_then(|(keys, classic)| placed(&with_boxes(moov, &keys, &classic)?, (at, end))).ok_or_else(unread)?;
    exchange(f, file, (at, end, len), &moov, cancel)?;
    Ok(true)
}

/// `file` (`f`, of `len` bytes) written beside itself with `moov` in place of what is at `at..end`,
/// then replaced by the new one.
fn exchange(mut f: File, file: &Path, (at, end, len): (u64, u64, u64), moov: &[u8], cancel: &AtomicBool) -> std::io::Result<()> {
    let needed = at + moov.len() as u64 + (len - end) + MARGIN;
    if file.parent().and_then(crate::transfer::free_space).is_some_and(|free| free < needed) {
        return Err(Error::new(ErrorKind::StorageFull, "no room to write the file beside itself"));
    }
    let (part, mut out) = crate::crypt::Part::file(file).map_err(|e| Error::other(format!("{e:?}")))?;
    // Before a byte is in it: a temporary file is the user's alone (#176).
    let who = f.metadata()?.permissions();
    if out.metadata()?.permissions() != who {
        out.set_permissions(who)?;
    }
    f.seek(SeekFrom::Start(0))?;
    copy(&mut f, &mut out, at, cancel)?;
    out.write_all(moov)?;
    f.seek(SeekFrom::Start(end))?;
    copy(&mut f, &mut out, len - end, cancel)?;
    // Windows does not replace a file that is open.
    drop((f, out));
    part.replace(file)
}

/// `len` bytes of `from` into `to`; `Interrupted` at Cancel.
fn copy(from: &mut File, to: &mut File, mut len: u64, cancel: &AtomicBool) -> std::io::Result<()> {
    while len > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(ErrorKind::Interrupted.into());
        }
        match std::io::copy(&mut (&mut *from).take(len.min(PIECE)), to)? {
            0 => return Err(ErrorKind::UnexpectedEof.into()),
            n => len -= n,
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
