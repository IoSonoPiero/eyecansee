//! The tags of the original in a new MP4, MOV or M4A (#457). FFmpeg writes either the classic tags
//! (`udta/meta`, "mdir"), which Windows' File Explorer shows, or every tag as a QuickTime key
//! (`+use_metadata_tags`, "mdta"), never both. It writes the keys, which lose nothing; here the
//! title, the artist and the like become classic tags, and the others, such as a phone's
//! (`com.android.*`, `com.apple.quicktime.*`), go in `moov/meta`, as phones write them. Nothing is
//! encoded again. The `moov` changes size and moves what comes after it, so the chunk offsets in it
//! change too. When this cannot be done the file stays as FFmpeg made it, with every tag as a key.
//!
//! A classic tag is not kept among the keys too: read from both places, FFmpeg 9 and the players
//! made with it show it twice ("title;title"). Without the interface.

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::mp4::find_in_file;
use crate::mp4_data::{Kid, content, kids, make, moov_of, replaced, table, u32_at, u64_at};

/// A tag as FFmpeg reads it: its name and its value.
type Tag = (String, String);

/// A QuickTime key: its name and the content of its `ilst` item, the `data` box with its type.
type Key = (Vec<u8>, Vec<u8>);

/// A classic tag: its code and the content of its `ilst` item, the same as a key's.
type Classic = (&'static [u8; 4], Vec<u8>);

/// Tags of the original about its own container: they say nothing of the new file, which has its own.
const OWN: [&str; 3] = ["major_brand", "minor_version", "compatible_brands"];

/// The classic tags made of text: FFmpeg's names of them and their codes in `udta/meta/ilst`.
const CLASSIC: [(&str, &[u8; 4]); 13] = [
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
    (ENCODER, b"\xA9too"),
];

/// The tag FFmpeg writes into every file.
const ENCODER: &str = "encoder";

/// Bytes copied between two looks at Cancel.
const PIECE: u64 = 16 << 20;

/// Left free on the disk beyond the new file.
const MARGIN: u64 = 16 << 20;

/// The tags of `new`, made by FFmpeg (`program`) from `original` with `+use_metadata_tags`, put
/// where File Explorer and the phones' programs look for them; `extra`: those added on the way
/// (`-metadata`). `converted`: the frames were encoded again, and no picture among the tags goes with
/// them, as in a photo changed (N07.d4). The file is written beside `new` and takes its place when
/// whole: at any error `new` stays as FFmpeg made it. `false`: nothing to write, `new` as it was.
pub(crate) fn keep(program: &Path, original: &Path, new: &Path, extra: &[Tag], converted: bool, cancel: &AtomicBool) -> std::io::Result<bool> {
    let mut f = File::open(new)?;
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
    let mut keys = keys_of(moov);
    let none = keys.is_empty();
    if none {
        // Into a 3GP FFmpeg writes neither.
        let tags = merged(read_tags(program, original)?, extra);
        keys = tags.iter().map(|(k, v)| Some((k.as_bytes().to_vec(), text(v)?))).collect::<Option<_>>().ok_or_else(unread)?;
    }
    let (mut raw, written) = (original_keys(original, extra), keys.len());
    if converted {
        without_pictures(&mut keys, &mut raw);
    }
    let whole = keys.len() == written;
    let (classic, keys) = sorted(as_they_were(keys, raw), dated(moov)).ok_or_else(unread)?;
    // Without a title or the like the file is right as it is, and is not written again.
    if whole && classic.iter().all(|(code, _)| CLASSIC.contains(&(ENCODER, code))) && (!none || keys.is_empty()) {
        return Ok(false);
    }
    let moov = with_boxes(moov, &keys, &classic).and_then(|m| placed(&m, (at, end))).ok_or_else(unread)?;
    exchange(f, new, (at, end, len), &moov, cancel)?;
    Ok(true)
}

fn unread() -> Error {
    Error::new(ErrorKind::InvalidData, "an index that cannot be made again")
}

/// The tags of a file as FFmpeg reads them.
fn read_tags(program: &Path, file: &Path) -> std::io::Result<Vec<Tag>> {
    let mut c = crate::ffmpeg::command(program);
    c.args(["-hide_banner", "-v", "error"]).args(crate::ffmpeg::input(&file.to_string_lossy()));
    let out = c.args(["-map_metadata", "0", "-map_chapters", "-1", "-f", "ffmetadata", "-"]).output()?;
    listed(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| Error::other(format!("the tags not read: {}", String::from_utf8_lossy(&out.stderr).trim())))
}

/// The tags of the video `original`, of any kind, that hold a picture written as a text
/// (`encode::texts::holds_data`), each with no value: FFmpeg writes none of that name then
/// (`-metadata name=`), as `keep` takes them out of an MP4 (R21.1). The log names them.
pub(crate) fn pictures_off(program: &Path, original: &Path) -> Vec<Tag> {
    let tags = read_tags(program, original).unwrap_or_else(|e| {
        log!("ffmpeg: the tags of {original:?} not looked at for pictures: {e}");
        Vec::new()
    });
    // A name with "=" cannot be told to FFmpeg, which ends it there.
    let off: Vec<Tag> = tags.into_iter().filter(|(k, v)| !k.contains('=') && crate::encode::texts::holds_data(v.as_bytes())).map(|(k, _)| (k, String::new())).collect();
    if !off.is_empty() {
        log!("ffmpeg: not kept in a converted video, they hold a picture: {:?}", off.iter().map(|(k, _)| k).collect::<Vec<_>>());
    }
    off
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

/// The text of a key, `None` for a value of another type.
fn text_of(item: &[u8]) -> Option<&str> {
    let data = content(item, &[b"data"])?;
    std::str::from_utf8(data.get(8..).filter(|_| u32_at(data, 0) == Some(1))?).ok()
}

/// Takes out of `keys`, written by FFmpeg, and of `raw`, the original's, those that hold a picture in
/// either: the log names them, without what they hold (D552).
fn without_pictures(keys: &mut Vec<Key>, raw: &mut Vec<Key>) {
    let gone: std::collections::BTreeSet<Vec<u8>> = keys.iter().chain(raw.iter()).filter(|(_, item)| holds_picture(item)).map(|(name, _)| name.clone()).collect();
    if gone.is_empty() {
        return;
    }
    keys.retain(|(name, _)| !gone.contains(name));
    raw.retain(|(name, _)| !gone.contains(name));
    log!("mp4: not kept in a converted video, they hold a picture: {:?}", gone.iter().map(|name| String::from_utf8_lossy(name)).collect::<Vec<_>>());
}

/// Whether the value of a key is a picture, or may hold one: of the types of GIF, JPEG, PNG and BMP, data as
/// they are told in a text (`encode::texts::holds_data`), or long and not a text.
fn holds_picture(item: &[u8]) -> bool {
    let picture = |c: &[u8]| {
        let (kind, value) = (u32_at(c, 0), c.get(8..).unwrap_or(c));
        // 1 and 2: UTF-8 and UTF-16.
        let text = kind == Some(2) || kind == Some(1) && std::str::from_utf8(value).is_ok();
        matches!(kind, Some(12 | 13 | 14 | 27)) || crate::encode::texts::holds_data(value) || (!text && value.len() > 1000)
    };
    kids(item).is_none_or(|boxes| boxes.iter().any(|(_, whole, header)| picture(&whole[*header..])))
}

/// The `keys` FFmpeg wrote, all of text, as the original has them (`raw`): a number a number again,
/// the place with all its decimals; and those of the original FFmpeg cannot read. A text FFmpeg
/// read otherwise stays as it did.
fn as_they_were(mut keys: Vec<Key>, raw: Vec<Key>) -> Vec<Key> {
    for (name, item) in raw {
        match keys.iter_mut().find(|(k, _)| *k == name) {
            Some(key) if text_of(&item).is_none_or(|t| name == b"location" || text_of(&key.1) == Some(t)) => key.1 = item,
            Some(_) => {}
            None => keys.push((name, item)),
        }
    }
    keys
}

/// Whether `moov` (its content) has the date in its header, `mvhd`.
fn dated(moov: &[u8]) -> bool {
    let date = content(moov, &[b"mvhd"]).and_then(|c| if *c.first()? == 1 { u64_at(c, 4) } else { u32_at(c, 4).map(u64::from) });
    date.is_some_and(|d| d > 0)
}

/// `keys` as classic tags, those that can be, and keys, the others. The date is left out when it is
/// in the header (`dated`); one read twice ("a;b"), which FFmpeg does not write there, is the first.
fn sorted(keys: Vec<Key>, dated: bool) -> Option<(Vec<Classic>, Vec<Key>)> {
    let (mut classic, mut others): (Vec<Classic>, _) = (Vec::new(), Vec::new());
    for (name, mut item) in keys {
        let is = |n: &str| name.eq_ignore_ascii_case(n.as_bytes());
        if OWN.iter().any(|n| is(n)) || (dated && is("creation_time")) {
            continue;
        }
        if is("creation_time") && let Some(date) = text_of(&item).map(crate::meta::first) {
            item = text(date)?;
        }
        let code = CLASSIC.iter().find(|(n, _)| is(n)).map(|c| c.1);
        match code.filter(|c| text_of(&item).is_some_and(|t| !t.is_empty()) && !classic.iter().any(|(there, _)| there == c)) {
            Some(code) => classic.push((code, item)),
            None => others.push((name, item)),
        }
    }
    Some((classic, others))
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

/// `udta/meta` with the `classic` tags, as FFmpeg writes it into an MP4.
fn classic_box(classic: &[Classic]) -> Option<Vec<u8>> {
    let mut items = Vec::new();
    for (code, item) in classic {
        items.extend(make(code, item)?);
    }
    let hdlr = make(b"hdlr", &[&[0; 8][..], b"mdirappl", &[0; 9]].concat())?;
    make(b"meta", &[vec![0; 4], hdlr, make(b"ilst", &items)?].concat())
}

/// `moov` (its content) with `keys` in a `meta` before `udta`, and in `udta` the `classic` tags first,
/// in place of the keys FFmpeg wrote there: of a tag that is in two places FFmpeg shows the last, so
/// the place of its own box stays the one shown.
fn with_boxes(moov: &[u8], keys: &[Key], classic: &[Classic]) -> Option<Vec<u8>> {
    let boxes = kids(moov)?;
    let udta = boxes.iter().position(|b| &b.0 == b"udta");
    let join = |boxes: &[Kid]| boxes.iter().flat_map(|b| b.1.iter().copied()).collect::<Vec<u8>>();
    let mut new = if keys.is_empty() { Vec::new() } else { keys_box(keys)? };
    let mut inside = if classic.is_empty() { Vec::new() } else { classic_box(classic)? };
    if let Some((_, whole, header)) = udta.map(|i| boxes[i]) {
        let kept: Vec<Kid> = kids(&whole[header..])?.into_iter().filter(|b| &b.0 != b"meta").collect();
        inside.extend(join(&kept));
    }
    new.extend(make(b"udta", &inside)?);
    let (before, after) = boxes.split_at(udta.unwrap_or(boxes.len()));
    Some([join(before), new, join(after.get(1..).unwrap_or_default())].concat())
}

/// The sample table (`stbl`'s content) with the chunks from `end` on moved by `delta`: an `stco`
/// whose offsets no longer fit 32 bits becomes a `co64`. `None` for one that cannot be read, a
/// chunk inside `moov` (`at..end`), or offsets of another kind (encrypted samples).
fn moved_stbl(stbl: &[u8], (at, end): (u64, u64), delta: i64) -> Option<Vec<u8>> {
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
            o => o.checked_add_signed(delta),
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

/// `moov` (its content, for what is at `at..end` in the file) as a whole box, with the chunks after
/// it where they will be. An `stco` that becomes a `co64` makes it larger, and moves them more.
fn placed(moov: &[u8], (at, end): (u64, u64)) -> Option<Vec<u8>> {
    let moved = |delta: i64| {
        let minf = |c: &[u8]| make(b"minf", &replaced(c, b"stbl", |c| moved_stbl(c, (at, end), delta))?);
        let trak = |c: &[u8]| make(b"trak", &replaced(c, b"mdia", |c| make(b"mdia", &replaced(c, b"minf", minf)?))?);
        let whole = make(b"moov", &replaced(moov, b"trak", trak)?)?;
        let grown = i64::try_from(whole.len()).ok()?.checked_sub_unsigned(end - at)?;
        Some((whole, grown))
    };
    // The least it can grow (or shrink), then more as long as tables do.
    let mut delta = moved(0)?.1;
    loop {
        match moved(delta)? {
            (whole, grown) if grown == delta => return Some(whole),
            (_, grown) if grown < delta => return None,
            (_, grown) => delta = grown,
        }
    }
}

/// `file` (`f`, of `len` bytes) written beside itself with `moov` in place of what is at `at..end`,
/// then replaced by the new one.
fn exchange(mut f: File, file: &Path, (at, end, len): (u64, u64, u64), moov: &[u8], cancel: &AtomicBool) -> std::io::Result<()> {
    let needed = at + moov.len() as u64 + (len - end) + MARGIN;
    if file.parent().and_then(crate::transfer::free_space).is_some_and(|free| free < needed) {
        return Err(Error::new(ErrorKind::StorageFull, "no space left on device to write the file beside itself"));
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
pub(crate) fn copy(from: &mut File, to: &mut impl Write, mut len: u64, cancel: &AtomicBool) -> std::io::Result<()> {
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
