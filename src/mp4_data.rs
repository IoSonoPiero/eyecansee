//! The data tracks some cameras write into their MP4 and MOV videos beside the picture and the
//! sound: a GoPro's GPS and sensors (`gpmd`), a drone's, a dashcam's… (`CAMERA`; a phone's
//! `meta` tracks are not among them). FFmpeg leaves out those it does not know, and Convert
//! leaves out all of them (`-dn`). Here they are copied from the original into the new MP4 or
//! MOV, written by FFmpeg with `moov` last (VTR, Piero, 19/12): their samples in an `mdat` of
//! their own just before `moov`, their `trak` at the end of `moov` with the offsets, the number
//! and the durations of the new file. The media data FFmpeg wrote is not touched. The timecode
//! (`tmcd`) FFmpeg writes again by itself; subtitles and closed captions are tracks FFmpeg
//! copies (`ffmpeg_tracks`).

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::mp4::{Rewritten, box_header, find_in_file, read_at};

/// The sample entries of a camera's data tracks, the only ones copied (the reviewer and Piero,
/// 19/12; way A). They are the camera formats exiftool 13.55 reads from a video's timed
/// metadata (`Image::ExifTool::QuickTime::Stream` in `QuickTimeStream.pl`), each with the
/// camera exiftool names:
/// - `gpmd`: GPMF of a GoPro, and of dashcams writing it (Kingslim, Rove, Vantrue, Wolfbox);
/// - `fdsc`: a GoPro's;
/// - `camm`: the camera motion metadata of 360 and action cameras (Insta360 and others);
/// - `djmd`, `dbgi`: a DJI camera's or drone's (Osmo Action 4);
/// - `rtmd`: a Sony camera's;
/// - `CTMD`: a Canon camera's (Canon Timed MetaData);
/// - `marl`: a GM car's dashcam;
/// - `RVMI`: a dashcam's GPS and sensors (software exiftool does not know);
/// - `ssmd`: a Rove R2-4K's or a Chigee AIO-5's (dashcams).
///
/// Left to FFmpeg, as before VTR: the phones' timed metadata, `mebx` of an iPhone and `mett` of
/// a phone using ARCore (Android, iPhone); `mett` is also a Parrot drone's, which the sample
/// entry cannot tell apart from a phone's, and stays out too (Piero, 19/12). The other formats
/// of that table are not data tracks: `tx3g` and `text` are subtitles FFmpeg copies, `JPEG` a
/// CR3's video track, `INSV` an Insta360's trailer.
const CAMERA: [&[u8; 4]; 10] = [b"gpmd", b"fdsc", b"camm", b"djmd", b"dbgi", b"rtmd", b"CTMD", b"marl", b"RVMI", b"ssmd"];

/// What became of the data tracks of a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTracks {
    /// The original has none.
    Nothing,
    /// Written into the new file.
    Copied,
    /// Not written (a full disk, a fragmented video, a table that cannot be read or asks for more
    /// than the original holds): the new file as FFmpeg made it, without them.
    NotWritten,
    /// Left out by Convert: the format chosen cannot hold them (MKV, WebM, AVI, GIF).
    NotHeld,
}

/// A box: its type, all of it, the size of its header.
pub(crate) type Kid<'a> = ([u8; 4], &'a [u8], usize);

/// The boxes inside `b`, the content of a box. A few bytes left at the end, too short for a
/// box, are left out. `None` for a box cut off.
pub(crate) fn kids(mut b: &[u8]) -> Option<Vec<Kid<'_>>> {
    let mut v = Vec::new();
    while b.len() >= 8 {
        let (kind, size) = box_header(b)?;
        let header = if b[..4] == [0, 0, 0, 1] { 16 } else { 8 };
        let size = if size == 0 { b.len() } else { usize::try_from(size).ok()? };
        if size < header || size > b.len() {
            return None;
        }
        v.push((kind, &b[..size], header));
        b = &b[size..];
    }
    Some(v)
}

/// The content of the first box along `path` inside `b`.
pub(crate) fn content<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |b, kind| kids(b)?.into_iter().find(|k| &k.0 == *kind).map(|(_, whole, header)| &whole[header..]))
}

/// A box of 32-bit size.
pub(crate) fn make(kind: &[u8; 4], content: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(content.len() + 8).ok()?;
    Some([&size.to_be_bytes()[..], kind, content].concat())
}

/// `b` (a box's content) with each box `kind` made again by `f` from its content.
pub(crate) fn replaced(b: &[u8], kind: &[u8; 4], mut f: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len());
    for (k, whole, header) in kids(b)? {
        if &k == kind {
            out.extend(f(&whole[header..])?);
        } else {
            out.extend_from_slice(whole);
        }
    }
    Some(out)
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// The handler of a track (`trak`'s content): "vide", "soun", "meta"…
fn handler(trak: &[u8]) -> Option<[u8; 4]> {
    content(trak, &[b"mdia", b"hdlr"])?.get(8..12)?.try_into().ok()
}

/// Whether a track is a camera's data: by the type of its first sample entry (`CAMERA`).
fn is_data(trak: &[u8]) -> bool {
    let entry = content(trak, &[b"mdia", b"minf", b"stbl", b"stsd"]).and_then(|stsd| stsd.get(12..16));
    entry.is_some_and(|e| CAMERA.iter().any(|c| &c[..] == e))
}

/// The number of a track, in its `tkhd`.
fn track_id(trak: &[u8]) -> Option<u32> {
    let tkhd = content(trak, &[b"tkhd"])?;
    u32_at(tkhd, if *tkhd.first()? == 1 { 20 } else { 12 })
}

/// The numbers of the tracks of `moov` (its content) with handler `kind`, in their order.
fn ids_of(moov: &[u8], kind: &[u8; 4]) -> Vec<u32> {
    let traks = kids(moov).unwrap_or_default().into_iter().filter(|k| &k.0 == b"trak");
    traks.filter_map(|(_, whole, header)| (handler(&whole[header..]).as_ref() == Some(kind)).then(|| track_id(&whole[header..])).flatten()).collect()
}

/// The movie's time scale, in `mvhd`.
fn timescale(moov: &[u8]) -> Option<u32> {
    let mvhd = content(moov, &[b"mvhd"])?;
    u32_at(mvhd, if *mvhd.first()? == 1 { 20 } else { 12 })
}

/// A table of a sample table box: its entries of `width` bytes after the version and the count.
pub(crate) fn table(b: &[u8], width: usize) -> Option<impl Iterator<Item = &[u8]>> {
    let count = usize::try_from(u32_at(b, 4)?).ok()?;
    let entries = b.get(8..8usize.checked_add(count.checked_mul(width)?)?)?;
    Some(entries.chunks_exact(width))
}

/// Offset in the original and size of each chunk of a track's samples, from its sample table
/// (`stbl`'s content). `None` for a table that cannot be read (`stz2`, cut off, sizes that do
/// not add up).
fn chunks(stbl: &[u8]) -> Option<Vec<(u64, u64)>> {
    let offsets: Vec<u64> = match (content(stbl, &[b"stco"]), content(stbl, &[b"co64"])) {
        (Some(c), _) => table(c, 4)?.map(|e| u32_at(e, 0).map(u64::from)).collect::<Option<_>>()?,
        (None, Some(c)) => table(c, 8)?.map(|e| u64_at(e, 0)).collect::<Option<_>>()?,
        _ => return None,
    };
    let runs: Vec<(u64, u64)> = table(content(stbl, &[b"stsc"])?, 12)?.map(|e| Some((u64::from(u32_at(e, 0)?), u64::from(u32_at(e, 4)?)))).collect::<Option<_>>()?;
    let stsz = content(stbl, &[b"stsz"])?;
    let (same, count) = (u64::from(u32_at(stsz, 4)?), usize::try_from(u32_at(stsz, 8)?).ok()?);
    let listed = if same == 0 { stsz.get(12..12usize.checked_add(count.checked_mul(4)?)?)? } else { &[] };
    let (mut sample, mut run) = (0usize, 0usize);
    let mut out = Vec::with_capacity(offsets.len());
    for (i, at) in offsets.into_iter().enumerate() {
        let chunk = i as u64 + 1;
        while runs.get(run + 1).is_some_and(|r| r.0 <= chunk) {
            run += 1;
        }
        let (first, n) = *runs.get(run)?;
        if first > chunk {
            return None;
        }
        let end = sample.checked_add(usize::try_from(n).ok()?)?;
        if end > count {
            return None;
        }
        let size = if same > 0 { same * n } else { listed[sample * 4..end * 4].as_chunks::<4>().0.iter().map(|e| u64::from(u32::from_be_bytes(*e))).sum() };
        out.push((at, size));
        sample = end;
    }
    Some(out)
}

/// A data track of the original: its `trak`'s content, its number, where its samples are.
struct Data<'a> {
    trak: &'a [u8],
    id: u32,
    chunks: Vec<(u64, u64)>,
}

/// The data tracks of the original's `moov` (its content): `Some(empty)` without any, `None`
/// for those that cannot be copied, as those of a fragmented video, whose samples are not in
/// the sample tables.
fn data_tracks(moov: &[u8]) -> Option<Vec<Data<'_>>> {
    let fragmented = content(moov, &[b"mvex"]).is_some();
    let mut v = Vec::new();
    for (kind, whole, header) in kids(moov)? {
        let trak = &whole[header..];
        if &kind != b"trak" || !is_data(trak) {
            continue;
        }
        if fragmented {
            return None;
        }
        v.push(Data { trak, id: track_id(trak)?, chunks: chunks(content(trak, &[b"mdia", b"minf", b"stbl"])?)? });
    }
    Some(v)
}

/// `t` of a time scale `from` in the time scale `to`.
fn rescale(t: u64, (from, to): (u32, u32)) -> u64 {
    if from == 0 { t } else { u64::try_from(u128::from(t) * u128::from(to) / u128::from(from)).unwrap_or(u64::MAX) }
}

/// The track header (`tkhd`'s content) with the number `id` and the duration in the new movie's
/// time scale.
fn tkhd(c: &[u8], id: u32, scales: (u32, u32)) -> Option<Vec<u8>> {
    let mut c = c.to_vec();
    if *c.first()? == 1 {
        let d = rescale(u64_at(&c, 28)?, scales);
        c.get_mut(20..24)?.copy_from_slice(&id.to_be_bytes());
        c.get_mut(28..36)?.copy_from_slice(&d.to_be_bytes());
    } else {
        let d = u32::try_from(rescale(u64::from(u32_at(&c, 20)?), scales)).unwrap_or(u32::MAX);
        c.get_mut(12..16)?.copy_from_slice(&id.to_be_bytes());
        c.get_mut(20..24)?.copy_from_slice(&d.to_be_bytes());
    }
    make(b"tkhd", &c)
}

/// The edit list (`elst`'s content) with its durations in the new movie's time scale; the times
/// in the track's own scale stay.
fn elst(c: &[u8], scales: (u32, u32)) -> Option<Vec<u8>> {
    let wide = *c.first()? == 1;
    let mut c = c.to_vec();
    let count = usize::try_from(u32_at(&c, 4)?).ok()?;
    let width = if wide { 20 } else { 12 };
    for i in 0..count {
        let at = 8usize.checked_add(i.checked_mul(width)?)?;
        if wide {
            let d = rescale(u64_at(&c, at)?, scales);
            c[at..at + 8].copy_from_slice(&d.to_be_bytes());
        } else {
            let d = u32::try_from(rescale(u64::from(u32_at(&c, at)?), scales)).unwrap_or(u32::MAX);
            c[at..at + 4].copy_from_slice(&d.to_be_bytes());
        }
    }
    make(b"elst", &c)
}

/// The references to other tracks (`tref`'s content) with the numbers of the new file; those to
/// tracks it does not have go. `Some(None)`: none left.
fn tref(c: &[u8], ids: &[(u32, u32)]) -> Option<Option<Vec<u8>>> {
    let mut out = Vec::new();
    for (kind, whole, header) in kids(c)? {
        let to: Vec<u8> = whole[header..].as_chunks::<4>().0.iter().filter_map(|e| ids.iter().find(|(old, _)| u32::from_be_bytes(*e) == *old)).flat_map(|(_, new)| new.to_be_bytes()).collect();
        if !to.is_empty() {
            out.extend(make(&kind, &to)?);
        }
    }
    Some(if out.is_empty() { None } else { Some(make(b"tref", &out)?) })
}

/// The sample table (`stbl`'s content) with the chunks at `offsets`: `stco`, or `co64` past 4 GB.
fn stbl(c: &[u8], offsets: &[u64]) -> Option<Vec<u8>> {
    let count = u32::try_from(offsets.len()).ok()?.to_be_bytes();
    let wide = offsets.iter().any(|&o| o > u64::from(u32::MAX));
    let entries: Vec<u8> = offsets.iter().flat_map(|&o| if wide { o.to_be_bytes().to_vec() } else { (o as u32).to_be_bytes().to_vec() }).collect();
    let table = make(if wide { b"co64" } else { b"stco" }, &[&[0, 0, 0, 0][..], &count, &entries].concat())?;
    let mut out = Vec::new();
    for (kind, whole, _) in kids(c)? {
        match &kind {
            b"stco" | b"co64" => out.extend_from_slice(&table),
            _ => out.extend_from_slice(whole),
        }
    }
    make(b"stbl", &out)
}

/// A data track of the original made for the new file: number `id`, durations in its time scale,
/// references through `ids`, chunks at `offsets`.
fn trak(t: &Data, id: u32, scales: (u32, u32), ids: &[(u32, u32)], offsets: &[u64]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for (kind, whole, header) in kids(t.trak)? {
        let c = &whole[header..];
        match &kind {
            b"tkhd" => out.extend(tkhd(c, id, scales)?),
            b"edts" => out.extend(make(b"edts", &replaced(c, b"elst", |e| elst(e, scales))?)?),
            b"tref" => out.extend(tref(c, ids)?.unwrap_or_default()),
            b"mdia" => out.extend(make(b"mdia", &replaced(c, b"minf", |m| make(b"minf", &replaced(m, b"stbl", |s| stbl(s, offsets))?))?)?),
            _ => out.extend_from_slice(whole),
        }
    }
    make(b"trak", &out)
}

/// The new file's `moov` (`copy`, its content) with the data `tracks` of the original's
/// (`original`, its content) at its end, their samples from `base` on; `mvhd` with the next
/// number free after them.
fn with_tracks(copy: &[u8], original: &[u8], tracks: &[Data], base: u64) -> Option<Vec<u8>> {
    let scales = (timescale(original)?, timescale(copy)?);
    let mvhd = content(copy, &[b"mvhd"])?;
    let mut next = u32_at(mvhd, mvhd.len().checked_sub(4)?)?.max(1);
    // The videos of the original are those of the new file, in their order.
    let mut ids: Vec<(u32, u32)> = ids_of(original, b"vide").into_iter().zip(ids_of(copy, b"vide")).collect();
    let first = next;
    for t in tracks {
        ids.push((t.id, next));
        next = next.checked_add(1)?;
    }
    let mut out = replaced(copy, b"mvhd", |c| {
        let mut c = c.to_vec();
        let at = c.len().checked_sub(4)?;
        c[at..].copy_from_slice(&next.to_be_bytes());
        make(b"mvhd", &c)
    })?;
    let mut at = base;
    for (t, id) in tracks.iter().zip(first..) {
        let offsets: Vec<u64> = t.chunks.iter().map(|&(_, size)| {
            let o = at;
            at += size;
            o
        }).collect();
        out.extend(trak(t, id, scales, &ids, &offsets)?);
    }
    make(b"moov", &out)
}

/// The `moov` of the MP4 or MOV `f`, whole, with where it starts. `None` without one, or one
/// too large to read.
pub(crate) fn moov_of(f: &mut (impl Read + Seek)) -> std::io::Result<Option<(u64, Vec<u8>)>> {
    let len = f.seek(SeekFrom::End(0))?;
    let Some((at, size)) = find_in_file(f, len, b"moov")? else { return Ok(None) };
    Ok(read_at(f, at, size)?.map(|m| (at, m)))
}

/// Whether the MP4 or MOV at `path` has a camera's data tracks.
pub fn has_data_tracks(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let Ok(Some((_, moov))) = moov_of(&mut f) else { return false };
    kids(&moov[8..]).unwrap_or_default().into_iter().any(|(kind, whole, header)| &kind == b"trak" && is_data(&whole[header..]))
}

/// The data tracks of `original` copied into `copy`, an MP4 or MOV that FFmpeg made from it with
/// `moov` last. On a write that fails (a full disk) the copy is put back as FFmpeg made it and
/// `NotWritten` returned; `Err` when that fails too, and the copy may then be cut off, or at
/// Cancel (`Interrupted`), the copy put back.
pub fn copy_data_tracks(original: &Path, copy: &Path, cancel: &AtomicBool) -> std::io::Result<DataTracks> {
    copy_data_tracks_with(original, copy, |path| std::fs::OpenOptions::new().read(true).write(true).open(path), cancel)
}

/// `copy_data_tracks`, with the copy opened by `open`.
pub(crate) fn copy_data_tracks_with<C: Rewritten>(original: &Path, copy: &Path, open: fn(&Path) -> std::io::Result<C>, cancel: &AtomicBool) -> std::io::Result<DataTracks> {
    let mut o = std::fs::File::open(original)?;
    let Some((_, omoov)) = moov_of(&mut o)? else { return Ok(DataTracks::Nothing) };
    let Some(tracks) = data_tracks(&omoov[8..]) else { return Ok(DataTracks::NotWritten) };
    if tracks.is_empty() {
        return Ok(DataTracks::Nothing);
    }
    // The chunks of a real track do not overlap: together they are never more than the original. A
    // table made to repeat them would fill the disk, so nothing is written. Held under the length
    // of a file, the sums from here on (`with_tracks`) cannot overflow.
    let whole = o.metadata()?.len();
    let payload = tracks.iter().flat_map(|t| &t.chunks).try_fold(0u64, |sum, c| sum.checked_add(c.1)).filter(|sum| *sum <= whole);
    let Some(payload) = payload else {
        log!("mp4: the camera's data tracks not written: their tables ask for more than the original's {whole} bytes");
        return Ok(DataTracks::NotWritten);
    };
    let mut c = open(copy)?;
    let len = c.seek(SeekFrom::End(0))?;
    let Some((at, cmoov)) = moov_of(&mut c)?.filter(|(at, m)| at + m.len() as u64 == len) else { return Ok(DataTracks::NotWritten) };
    let header = if payload + 8 > u64::from(u32::MAX) { 16 } else { 8 };
    let Some(moov) = cmoov.get(8..).and_then(|copied| with_tracks(copied, &omoov[8..], &tracks, at + header)) else { return Ok(DataTracks::NotWritten) };
    match write(&mut c, &mut o, (at, header, payload), &tracks, &moov, cancel) {
        Ok(()) => Ok(DataTracks::Copied),
        Err(e) => {
            log!("mp4: the camera's data tracks not written ({e}): the copy put back as FFmpeg made it");
            c.set_len(at)?;
            c.seek(SeekFrom::Start(at))?;
            c.write_all(&cmoov)?;
            c.set_len(at + cmoov.len() as u64)?;
            if e.kind() == std::io::ErrorKind::Interrupted { Err(e) } else { Ok(DataTracks::NotWritten) }
        }
    }
}

/// From `at` on in `c`: an `mdat` with the samples of `tracks` read from `o`, then `moov`;
/// `Interrupted` at Cancel.
fn write(c: &mut impl Rewritten, o: &mut std::fs::File, (at, header, payload): (u64, u64, u64), tracks: &[Data], moov: &[u8], cancel: &AtomicBool) -> std::io::Result<()> {
    c.seek(SeekFrom::Start(at))?;
    if header == 16 {
        c.write_all(&[&1u32.to_be_bytes()[..], b"mdat", &(payload + 16).to_be_bytes()].concat())?;
    } else {
        c.write_all(&[&((payload + 8) as u32).to_be_bytes()[..], b"mdat"].concat())?;
    }
    for &(from, size) in tracks.iter().flat_map(|t| &t.chunks) {
        o.seek(SeekFrom::Start(from))?;
        crate::mp4::tags::copy(o, c, size, cancel)?;
    }
    c.write_all(moov)?;
    let end = c.stream_position()?;
    c.set_len(end)
}

#[cfg(test)]
#[path = "mp4_data_tests.rs"]
pub(crate) mod tests;
