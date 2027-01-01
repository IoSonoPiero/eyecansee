//! The preview some cameras store inside their MP4 files, which gives a thumbnail without opening
//! the video: `moov/udta/thmb` (a dashcam) or the standard cover
//! `moov/udta/meta/ilst/covr` (DJI Mini 4 Pro: 1280×720, ~625 KB; music and films too). 2026-10-27.
//! Also a video shown turned: that of a Motion Photo with its photo (`turned`, #54), and a file by
//! itself (`turn_file`). The tags of a new video: `tags`.

pub(crate) mod tags;

/// Bytes read from the start of a video to look for the preview: the whole `moov` of a
/// fragmented dashcam video fits (12 KB for 3 minutes).
pub const HEAD: u64 = 64 << 10;

/// Largest preview read.
pub const IMAGE_MAX: u64 = 4 << 20;

/// Type and whole size of the box whose header starts `header` (at least 16 bytes, or what is
/// left of the file); size 0 means "to the end of the file" and is returned as 0.
pub fn box_header(header: &[u8]) -> Option<([u8; 4], u64)> {
    let size = u32::from_be_bytes(header.get(..4)?.try_into().ok()?) as u64;
    let kind = header.get(4..8)?.try_into().ok()?;
    let size = if size == 1 { u64::from_be_bytes(header.get(8..16)?.try_into().ok()?) } else { size };
    (size == 0 || size >= 8).then_some((kind, size))
}

/// The preview, if `head` holds the whole `moov`.
pub fn thumbnail(head: &[u8]) -> Option<&[u8]> {
    let udta = child(child(head, b"moov")?, b"udta")?;
    match child(udta, b"thmb") {
        Some(thmb) => image(thmb),
        None => image(child(child(child(udta, b"meta")?.get(4..)?, b"ilst")?, b"covr")?),
    }
}

/// A JPEG or PNG: the content itself (`thmb`), or inside a `data` box after its type and
/// locale (`covr`).
pub fn image(content: &[u8]) -> Option<&[u8]> {
    let picture = |b: &[u8]| b.starts_with(&[0xFF, 0xD8]) || b.starts_with(b"\x89PNG");
    if picture(content) {
        return Some(content);
    }
    let data = child(content, b"data")?.get(8..)?;
    picture(data).then_some(data)
}

/// The content of the first box of type `kind` among the boxes in `data`.
fn child<'a>(mut data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    while data.len() >= 8 {
        let size = u32::from_be_bytes(data[..4].try_into().ok()?) as usize;
        let (header, size) = match size {
            1 => (16, usize::try_from(u64::from_be_bytes(data.get(8..16)?.try_into().ok()?)).ok()?),
            0 => (8, data.len()), // to the end
            s => (8, s),
        };
        if size < header || size > data.len() {
            return None; // cut off: the box goes past what was read
        }
        if &data[4..8] == kind {
            return Some(&data[header..size]);
        }
        data = &data[size..];
    }
    None
}

/// A box of 32-bit size: header and content.
fn boxed(kind: &[u8; 4], content: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(content.len() + 8).ok()?;
    Some([&size.to_be_bytes()[..], kind, content].concat())
}

/// The camera's own preview, `moov/udta/thmb`, as a whole box; `moov` is the box's content.
fn thmb_box(moov: &[u8]) -> Option<Vec<u8>> {
    boxed(b"thmb", child(child(moov, b"udta")?, b"thmb")?)
}

/// `moov` (the whole box) with the boxes `extra` at the end of its `udta`, made if missing.
/// `None` for 64-bit sizes, a box cut off, or a `thmb` already there.
fn with_in_udta(moov: &[u8], extra: &[u8]) -> Option<Vec<u8>> {
    if u32::from_be_bytes(moov.get(..4)?.try_into().ok()?) as usize != moov.len() || moov.len() < 8 {
        return None;
    }
    let (mut content, mut rest, mut found) = (Vec::new(), &moov[8..], false);
    while !rest.is_empty() {
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        if size < 8 || size > rest.len() {
            return None;
        }
        let b = &rest[..size];
        if &b[4..8] == b"udta" {
            if child(&b[8..], b"thmb").is_some() {
                return None;
            }
            content.extend(boxed(b"udta", &[&b[8..], extra].concat())?);
            found = true;
        } else {
            content.extend_from_slice(b);
        }
        rest = &rest[size..];
    }
    if !found {
        content.extend(boxed(b"udta", extra)?);
    }
    boxed(b"moov", &content)
}

/// The top-level boxes looked at in a file. One of a fragmented video has two or three for each
/// fragment, a second or more long: days of it. A file of empty boxes, eight bytes each, was read
/// one header at a time to its end, hours for a large one on a phone or a server (audit N07.d3).
const MOST_BOXES: usize = 1_000_000;

/// Offset and size of the top-level box `kind` of a file, reading only the headers.
pub(crate) fn find_in_file(f: &mut (impl std::io::Read + std::io::Seek), len: u64, kind: &[u8; 4]) -> std::io::Result<Option<(u64, u64)>> {
    find_within(f, len, kind, MOST_BOXES)
}

/// `find_in_file`, among the first `most` boxes.
fn find_within(f: &mut (impl std::io::Read + std::io::Seek), len: u64, kind: &[u8; 4], most: usize) -> std::io::Result<Option<(u64, u64)>> {
    use std::io::SeekFrom;
    let (mut at, mut seen) = (0u64, 0);
    while at.checked_add(8).is_some_and(|end| end <= len) {
        if seen == most {
            log!("mp4: no {} box in the first {most}", String::from_utf8_lossy(kind));
            return Ok(None);
        }
        seen += 1;
        let mut header = [0u8; 16];
        f.seek(SeekFrom::Start(at))?;
        let n = f.read(&mut header)?;
        let Some((k, size)) = box_header(&header[..n]) else { return Ok(None) };
        let size = if size == 0 { len - at } else { size };
        // A size that goes past what a file can hold (it would wrap and start again from the
        // top, without end): not a file to read.
        let Some(next) = at.checked_add(size) else { return Ok(None) };
        if &k == kind {
            return Ok((next <= len).then_some((at, size)));
        }
        at = next;
    }
    Ok(None)
}

/// The whole box at `at`, of `size` bytes (at most 64 MB: a `moov` of sample tables).
pub(crate) fn read_at(f: &mut (impl std::io::Read + std::io::Seek), at: u64, size: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::SeekFrom;
    if size > 64 << 20 {
        return Ok(None);
    }
    let mut b = vec![0; size as usize];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut b)?;
    Ok(Some(b))
}

/// The camera's own preview of the video at `path` (`moov/udta/thmb`, a dashcam's) as a whole
/// box, read from its `moov` wherever it is in the file.
fn camera_preview(path: &std::path::Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let Some((at, size)) = find_in_file(&mut f, len, b"moov")? else { return Ok(None) };
    Ok(read_at(&mut f, at, size)?.and_then(|m| thmb_box(m.get(8..)?)))
}

/// The video at `path` has the camera's own preview (`moov/udta/thmb`, a dashcam's), the one
/// `copy_preview` writes into a copy; a cover (`covr`) is not such a preview.
pub fn has_camera_preview(path: &std::path::Path) -> bool {
    camera_preview(path).is_ok_and(|p| p.is_some())
}

/// What the preview is written into: the copy, read, written over and cut. A file; in the tests
/// also one whose writes stop half way, as on a full disk.
pub(crate) trait Rewritten: std::io::Read + std::io::Write + std::io::Seek {
    fn set_len(&mut self, len: u64) -> std::io::Result<()>;
}

impl Rewritten for std::fs::File {
    fn set_len(&mut self, len: u64) -> std::io::Result<()> {
        std::fs::File::set_len(self, len)
    }
}

/// The camera's preview (`moov/udta/thmb`, a dashcam's) of `original` written into `copy`,
/// which FFmpeg made without it (it does not know the box). Only when the copy's `moov` is the
/// last box of the file, as FFmpeg writes it without `+faststart`: the sample tables point to the
/// media data before it, so `moov` can grow. `false` when there was nothing to do.
pub fn copy_preview(original: &std::path::Path, copy: &std::path::Path) -> std::io::Result<bool> {
    copy_preview_with(original, copy, |path| std::fs::OpenOptions::new().read(true).write(true).open(path))
}

/// `copy_preview`, with the copy opened by `open`.
pub(crate) fn copy_preview_with<C: Rewritten>(original: &std::path::Path, copy: &std::path::Path, open: fn(&std::path::Path) -> std::io::Result<C>) -> std::io::Result<bool> {
    use std::io::SeekFrom;
    let Some(thmb) = camera_preview(original)? else { return Ok(false) };
    let mut c = open(copy)?;
    let len = c.seek(SeekFrom::End(0))?;
    let Some((at, size)) = find_in_file(&mut c, len, b"moov")?.filter(|(at, size)| at + size == len) else { return Ok(false) };
    let Some(moov) = read_at(&mut c, at, size)?.and_then(|m| with_in_udta(&m, &thmb)) else { return Ok(false) };
    c.seek(SeekFrom::Start(at))?;
    c.write_all(&moov)?;
    c.set_len(at + moov.len() as u64)?;
    Ok(true)
}

/// The boxes in `b[from..to]`: type, start of the content and end, as offsets in `b`.
fn boxes(b: &[u8], from: usize, to: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut v = Vec::new();
    let mut at = from;
    while at + 8 <= to {
        let Some((kind, size)) = box_header(&b[at..to]) else { break };
        let header = if b[at..at + 4] == [0, 0, 0, 1] { 16 } else { 8 };
        let end = if size == 0 { to } else { at.saturating_add(usize::try_from(size).unwrap_or(usize::MAX)) };
        if end > to || end < at + header {
            break;
        }
        v.push((kind, at + header, end));
        at = end;
    }
    v
}

/// The content of the box at `path` in `b[from..to]`: its start and end, as offsets in `b`.
fn inside(b: &[u8], path: &[&[u8; 4]], from: usize, to: usize) -> Option<(usize, usize)> {
    path.iter().try_fold((from, to), |(s, e), kind| boxes(b, s, e).into_iter().find(|b| &b.0 == *kind).map(|b| (b.1, b.2)))
}

/// The handler of the track in `b[from..to]`: "vide", "soun"…
fn handler(b: &[u8], from: usize, to: usize) -> Option<&[u8]> {
    inside(b, &[b"mdia", b"hdlr"], from, to).and_then(|(s, _)| b.get(s + 8..s + 12))
}

/// A video track of an MP4 or a MOV.
struct Track {
    /// Where its display matrix is; its width and height come after it.
    matrix: usize,
    /// Played: the first flag of its header. FFmpeg clears it on every other video track it
    /// writes, a MOV on the pictures of its chapters.
    enabled: bool,
    /// Of one picture: a cover or a preview.
    still: bool,
}

/// The video tracks of `video`, whole or its `moov` alone. `None` for one whose header is too
/// short for a matrix.
fn video_tracks(video: &[u8]) -> Option<Vec<Track>> {
    let (ms, me) = inside(video, &[b"moov"], 0, video.len())?;
    let mut tracks = Vec::new();
    for (_, ts, te) in boxes(video, ms, me).into_iter().filter(|b| &b.0 == b"trak") {
        let Some((s, end)) = inside(video, &[b"tkhd"], ts, te) else { continue };
        if handler(video, ts, te) != Some(b"vide") {
            continue;
        }
        // After version 0's 32-bit or version 1's 64-bit times.
        let matrix = s + if video.get(s)? == &1 { 52 } else { 40 };
        if matrix + 44 > end {
            return None;
        }
        let pictures = inside(video, &[b"mdia", b"minf", b"stbl", b"stsz"], ts, te).and_then(|(s, _)| video.get(s + 8..s + 12));
        tracks.push(Track { matrix, enabled: video[s + 3] & 1 == 1, still: pictures == Some(&[0, 0, 0, 1]) });
    }
    Some(tracks)
}

/// `video` (a whole MP4 or MOV, the video of a Motion Photo) shown turned by `turn` as its
/// photo is: the display matrix in the `tkhd` of each video track changed, nothing encoded again
/// (#54). `None` without a video track to change.
pub fn turned(video: &[u8], turn: crate::transform::Turn) -> Option<Vec<u8>> {
    turned_tracks(video, turn, &video_tracks(video)?)
}

/// `turned`, of `tracks` alone. The upper left corner of each stays at the point it was, for four
/// quarter turns to give the same bytes back.
fn turned_tracks(video: &[u8], turn: crate::transform::Turn, tracks: &[Track]) -> Option<Vec<u8>> {
    // Display coordinates (y down), a point as a row: p' = p·M. Flip x, then clockwise quarters.
    let (flip, quarter) = turn.parts();
    let mut t: [[i64; 2]; 2] = if flip { [[-1, 0], [0, 1]] } else { [[1, 0], [0, 1]] };
    for _ in 0..quarter {
        t = [[-t[0][1], t[0][0]], [-t[1][1], t[1][0]]];
    }
    let mut out = video.to_vec();
    for m in tracks.iter().map(|t| t.matrix) {
        let get = |i: usize| -> Option<i64> { Some(i32::from_be_bytes(video.get(m + 4 * i..m + 4 * i + 4)?.try_into().ok()?) as i64) };
        let (a, b, c, d) = (get(0)?, get(1)?, get(3)?, get(4)?);
        let (w, h) = (get(9)? as u32 as i64, get(10)? as u32 as i64);
        let left = least([a, b, c, d], w, h)?;
        let (a, b, c, d) = (a * t[0][0] + b * t[1][0], a * t[0][1] + b * t[1][1], c * t[0][0] + d * t[1][0], c * t[0][1] + d * t[1][1]);
        // Moved back to where it started.
        let now = least([a, b, c, d], w, h)?;
        let (tx, ty) = (get(6)?.checked_add(left.0)?.checked_sub(now.0)?, get(7)?.checked_add(left.1)?.checked_sub(now.1)?);
        for (i, v) in [(0, a), (1, b), (3, c), (4, d), (6, tx), (7, ty)] {
            out[m + 4 * i..m + 4 * i + 4].copy_from_slice(&i32::try_from(v).ok()?.to_be_bytes());
        }
    }
    (!tracks.is_empty()).then_some(out)
}

/// The least x and y of the corners of a picture of `w` × `h` under a matrix (16.16, as the
/// sizes). `None` for corners that do not fit 64 bits (a damaged track).
fn least([a, b, c, d]: [i64; 4], w: i64, h: i64) -> Option<(i64, i64)> {
    let corner = |x: i64, y: i64| Some((x.checked_mul(a)?.checked_add(y.checked_mul(c)?)? >> 16, x.checked_mul(b)?.checked_add(y.checked_mul(d)?)? >> 16));
    let corners = [corner(0, 0)?, corner(w, 0)?, corner(0, h)?, corner(w, h)?];
    Some((corners.iter().map(|p| p.0).min()?, corners.iter().map(|p| p.1).min()?))
}

/// The MP4 or MOV `f` shown turned by `quarters` clockwise quarter turns: the display matrix of its
/// video tracks written over, at its place. Every other byte stays, so every track does: FFmpeg
/// left out of an MP4 the data tracks it does not know, and took their label from those of a MOV.
/// A cover, a preview and a track that is not played stay as they are, as FFmpeg left them, which
/// turned the first track alone. Of the file only the headers and the `moov` are read. `false`: no
/// video track found, nothing written.
pub fn turn_file(f: &mut (impl std::io::Read + std::io::Write + std::io::Seek), quarters: u8) -> std::io::Result<bool> {
    use std::io::SeekFrom;
    let len = f.seek(SeekFrom::End(0))?;
    let Some((at, size)) = find_in_file(f, len, b"moov")? else { return Ok(false) };
    let turn = (0..quarters).fold(crate::transform::Turn::default(), |t, _| t.then(crate::transform::Op::Cw));
    let shown = |moov: Vec<u8>| {
        let mut tracks = video_tracks(&moov)?;
        match tracks.iter().any(|t| t.enabled && !t.still) {
            true => tracks.retain(|t| t.enabled && !t.still),
            false => tracks.truncate(1),
        }
        turned_tracks(&moov, turn, &tracks)
    };
    let Some(moov) = read_at(f, at, size)?.and_then(shown) else { return Ok(false) };
    f.seek(SeekFrom::Start(at))?;
    f.write_all(&moov)?;
    Ok(true)
}

/// The first subtitle tracks of the MP4 or MOV `f`, new from FFmpeg, turned off where `off` says so,
/// in their order (SUBDEF): the "enabled" flag of their header cleared at its place, one byte
/// each, every other byte as it was. `false`, and nothing written: not a file as FFmpeg writes it
/// (`subtitle_flags`), or with fewer subtitles than `off`.
pub fn subtitles_off(f: &mut (impl std::io::Read + std::io::Write + std::io::Seek), off: &[bool]) -> std::io::Result<bool> {
    use std::io::SeekFrom;
    let len = f.seek(SeekFrom::End(0))?;
    let Some((at, size)) = find_in_file(f, len, b"moov")? else { return Ok(false) };
    let Some(moov) = read_at(f, at, size)? else { return Ok(false) };
    let Some(flags) = subtitle_flags(&moov).filter(|flags| flags.len() >= off.len()) else { return Ok(false) };
    for (&flag, _) in flags.iter().zip(off).filter(|(_, off)| **off) {
        f.seek(SeekFrom::Start(at + flag as u64))?;
        f.write_all(&[moov[flag] & !1])?;
    }
    Ok(true)
}

/// Where the byte with the "enabled" flag of each subtitle track of `moov` is: "sbtl" in an MP4,
/// where "text" are the titles of the chapters, copied (Copy without audio) even before the
/// subtitles; "text" in a MOV, where FFmpeg writes those of the chapters last. `None`: a
/// fragmented file, or a track header not of version 0 or 1 with its size.
fn subtitle_flags(moov: &[u8]) -> Option<Vec<usize>> {
    let (s, e) = inside(moov, &[b"moov"], 0, moov.len())?;
    let children = boxes(moov, s, e);
    if children.iter().any(|b| &b.0 == b"mvex") {
        return None;
    }
    let of = |kind: &[u8; 4]| children.iter().copied().filter(|b| &b.0 == b"trak" && handler(moov, b.1, b.2) == Some(kind)).collect::<Vec<_>>();
    let (sbtl, text) = (of(b"sbtl"), of(b"text"));
    let subtitles = if sbtl.is_empty() { text } else { sbtl };
    subtitles.into_iter().map(|(_, ts, te)| {
        let (s, end) = inside(moov, &[b"tkhd"], ts, te)?;
        matches!((moov.get(s)?, end - s), (0, 84) | (1, 96)).then_some(s + 3)
    })
    .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::thumbnail;

    pub(crate) fn mp4_box(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut b = ((content.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(content);
        b
    }

    /// `jpeg` written into the video `file` as a dashcam stores its own preview, in
    /// `moov/udta/thmb`; its `moov` must be the last box, as FFmpeg writes it without `+faststart`.
    #[cfg(unix)] // only for `batch::tests::camera_preview*`, which run FFmpeg as a script
    pub(crate) fn put_camera_preview(file: &std::path::Path, jpeg: &[u8]) {
        let mut b = std::fs::read(file).unwrap();
        let (at, size) = super::find_in_file(&mut std::io::Cursor::new(&b), b.len() as u64, b"moov").unwrap().unwrap();
        assert_eq!(at + size, b.len() as u64, "moov is not last");
        let moov = super::with_in_udta(&b[at as usize..], &mp4_box(b"thmb", jpeg)).unwrap();
        b.truncate(at as usize);
        b.extend(moov);
        std::fs::write(file, b).unwrap();
    }

    /// The camera's own preview of the video `file`, as `copy_preview` finds it there.
    #[cfg(unix)] // only for `batch::tests::camera_preview*`, which run FFmpeg as a script
    pub(crate) fn camera_preview_of(file: &std::path::Path) -> Option<Vec<u8>> {
        super::camera_preview(file).unwrap().map(|thmb| thmb[8..].to_vec())
    }

    /// The top-level boxes of the video `file`, in order.
    pub(crate) fn top_boxes(file: &std::path::Path) -> Vec<String> {
        let b = std::fs::read(file).unwrap();
        super::boxes(&b, 0, b.len()).iter().map(|(kind, _, _)| String::from_utf8_lossy(kind).into_owned()).collect()
    }

    /// A track: `tkhd` version 0 with the identity matrix and `w` × `h`, `hdlr` of `handler`.
    fn trak(handler: &[u8; 4], w: u32, h: u32) -> Vec<u8> {
        track(handler, w, h, true, 30)
    }

    /// `trak`, played or not, of so many pictures.
    fn track(handler: &[u8; 4], w: u32, h: u32, enabled: bool, pictures: u32) -> Vec<u8> {
        let one = 1u32 << 16;
        let matrix: Vec<u8> = [one, 0, 0, 0, one, 0, 0, 0, 1 << 30].iter().flat_map(|v| v.to_be_bytes()).collect();
        let tkhd = [&[0, 0, 0, u8::from(enabled)][..], &[0u8; 36], &matrix, &(w << 16).to_be_bytes(), &(h << 16).to_be_bytes()].concat();
        let hdlr = [&[0u8; 8][..], handler, &[0; 13]].concat();
        let stsz = mp4_box(b"stsz", &[&[0u8; 8][..], &pictures.to_be_bytes()].concat());
        let minf = mp4_box(b"minf", &mp4_box(b"stbl", &stsz));
        mp4_box(b"trak", &[mp4_box(b"tkhd", &tkhd), mp4_box(b"mdia", &[mp4_box(b"hdlr", &hdlr), minf].concat())].concat())
    }

    /// The matrix (a, b, c, d, x, y, in units) of the `n`th track of a file made by `video`.
    fn matrix(file: &[u8], n: usize) -> [i32; 6] {
        let at = file.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").nth(n).unwrap().0 + 4 + 40;
        let v = |i: usize| i32::from_be_bytes(file[at + 4 * i..at + 4 * i + 4].try_into().unwrap()) >> 16;
        [v(0), v(1), v(3), v(4), v(6), v(7)]
    }

    /// A Motion Photo's video, `w` × `h`: `ftyp`, then `moov` with a sound track and a video track.
    pub(crate) fn video(w: u32, h: u32) -> Vec<u8> {
        let moov = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 20]), trak(b"soun", 0, 0), trak(b"vide", w, h)].concat());
        [mp4_box(b"ftyp", b"mp42mp42"), moov, mp4_box(b"mdat", &[9; 30])].concat()
    }

    /// Only the video track turns: a quarter clockwise (x' = -y + h, y' = x), a flip (x' = -x + w),
    /// four quarters back to the start; nothing else of the file changes.
    #[test]
    fn video_turned() {
        use crate::transform::{Op, Turn};
        let file = video(160, 90);
        let cw = super::turned(&file, Turn::default().then(Op::Cw)).unwrap();
        assert_eq!(cw.len(), file.len());
        assert_eq!((matrix(&cw, 0), matrix(&cw, 1)), ([1, 0, 0, 1, 0, 0], [0, 1, -1, 0, 90, 0]));
        let flip = super::turned(&file, Turn::default().then(Op::FlipH)).unwrap();
        assert_eq!(matrix(&flip, 1), [-1, 0, 0, 1, 160, 0]);
        let mut back = file.clone();
        for _ in 0..4 {
            back = super::turned(&back, Turn::default().then(Op::Cw)).unwrap();
        }
        assert_eq!(back, file);
        assert_eq!(super::turned(&[mp4_box(b"ftyp", b"mp42"), mp4_box(b"moov", &trak(b"soun", 0, 0))].concat(), Turn::default()), None);
    }

    /// Beside the video, what is not it stays as it was: a track that is not played, before or
    /// after it, a cover of one picture. Alone, each is turned. With a Motion Photo all turn.
    #[test]
    fn covers_not_turned() {
        use crate::transform::{Op, Turn};
        let (video, other) = (trak(b"vide", 160, 90), trak(b"vide", 80, 40));
        let (off, cover, off_cover) = (track(b"vide", 80, 40, false, 30), track(b"vide", 80, 40, true, 1), track(b"vide", 80, 40, false, 1));
        let cases: [(&str, Vec<u8>, &[bool]); 10] = [
            ("not played after", [&video[..], &off].concat(), &[true, false]),
            ("not played before", [&off[..], &video].concat(), &[false, true]),
            ("cover after", [&video[..], &cover].concat(), &[true, false]),
            ("cover before", [&cover[..], &video].concat(), &[false, true]),
            ("cover not played", [&video[..], &off_cover].concat(), &[true, false]),
            ("two videos and a cover", [&video[..], &other, &cover].concat(), &[true, true, false]),
            ("cover alone", [&cover[..]].concat(), &[true]),
            ("not played alone", [&off[..]].concat(), &[true]),
            ("none played", [&off[..], &off].concat(), &[true, false]),
            ("a cover and one not played", [&cover[..], &off].concat(), &[true, false]),
        ];
        for (what, tracks, turns) in cases {
            let file = mp4_box(b"moov", &tracks);
            let mut f = std::io::Cursor::new(file.clone());
            assert!(super::turn_file(&mut f, 1).unwrap(), "{what}");
            let got: Vec<bool> = (0..turns.len()).map(|n| matrix(f.get_ref(), n) != matrix(&file, n)).collect();
            assert_eq!(got, turns, "{what}");
            let all = super::turned(&file, Turn::default().then(Op::Cw)).unwrap();
            assert!((0..turns.len()).all(|n| matrix(&all, n) != matrix(&file, n)), "{what}: Motion Photo");
        }
    }

    /// A file turned in place: `moov` first or last, after or with a size of 64 bits, with a size
    /// of 0 (to the end), in pieces (`moof`), two video tracks, already turned, with its picture
    /// away from the corner. Only bytes of the matrices change, four quarters give the same file
    /// back, and a quarter is that of `turned`.
    #[test]
    fn file_turned() {
        use crate::transform::{Op, Turn};
        let large = |kind: &[u8; 4], content: &[u8]| [&1u32.to_be_bytes()[..], kind, &(content.len() as u64 + 16).to_be_bytes(), content].concat();
        let to_the_end = |content: &[u8]| [&[0; 4], &b"moov"[..], content].concat();
        let (ftyp, mdat) = (mp4_box(b"ftyp", b"mp42mp42"), mp4_box(b"mdat", &[9; 30]));
        let data = mp4_box(b"trak", &mp4_box(b"mdia", &[mp4_box(b"hdlr", &[&[0u8; 8][..], b"meta", &[0; 13]].concat()), mp4_box(b"stsd", b"mett")].concat()));
        let tracks = [mp4_box(b"mvhd", &[0; 20]), trak(b"soun", 0, 0), data.clone(), trak(b"vide", 160, 90)].concat();
        let moov = mp4_box(b"moov", &tracks);
        let mut away = video(160, 90);
        let at = away.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").nth(1).unwrap().0 + 4 + 40;
        for (i, v) in [(0, 0), (1, 1 << 16), (3, -1 << 16), (4, 0), (6, 0), (7, 5 << 16)] {
            away[at + 4 * i..at + 4 * i + 4].copy_from_slice(&i32::to_be_bytes(v));
        }
        let files = [
            ("first", [ftyp.clone(), moov.clone(), mdat.clone()].concat(), 1),
            ("last", [ftyp.clone(), mdat.clone(), moov.clone()].concat(), 1),
            ("64 bits", [ftyp.clone(), large(b"mdat", &[9; 30]), large(b"moov", &tracks)].concat(), 1),
            ("to the end", [ftyp.clone(), mdat.clone(), to_the_end(&tracks)].concat(), 1),
            ("in pieces", [ftyp.clone(), moov.clone(), mp4_box(b"moof", &[1; 40]), mdat.clone(), mp4_box(b"moof", &[2; 40]), mdat.clone()].concat(), 1),
            ("no ftyp", [moov.clone(), mdat.clone()].concat(), 1),
            ("two videos", [ftyp.clone(), mp4_box(b"moov", &[trak(b"vide", 160, 90), data, trak(b"vide", 80, 40)].concat()), mdat.clone()].concat(), 2),
            ("turned, away from the corner", away, 1),
        ];
        for (what, file, videos) in files {
            let mut f = std::io::Cursor::new(file.clone());
            assert!(super::turn_file(&mut f, 1).unwrap(), "{what}");
            let changed: Vec<usize> = (0..file.len()).filter(|&i| f.get_ref()[i] != file[i]).collect();
            assert!(!changed.is_empty() && f.get_ref().len() == file.len(), "{what}");
            let matrices: Vec<usize> = file.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").map(|(i, _)| i + 44).collect();
            assert!(changed.iter().all(|i| matrices.iter().any(|m| (*m..m + 36).contains(i))), "{what}: {changed:?}");
            assert_eq!(matrices.iter().filter(|m| changed.iter().any(|i| (**m..**m + 36).contains(i))).count(), videos, "{what}");
            assert_eq!(super::turned(&file, Turn::default().then(Op::Cw)).as_ref(), Some(f.get_ref()), "{what}");
            let mut three = std::io::Cursor::new(file.clone());
            assert!(super::turn_file(&mut three, 3).unwrap());
            assert!(super::turn_file(&mut f, 1).unwrap() && super::turn_file(&mut f, 1).unwrap());
            assert!(f.get_ref() == three.get_ref(), "{what}: three quarters");
            assert!(super::turn_file(&mut f, 1).unwrap() && *f.get_ref() == file, "{what}: four quarters");
        }
    }

    /// What is not understood is not written: no `moov`, one cut off or too large to hold, no video
    /// track, its header too short for a matrix.
    #[test]
    fn file_not_turned() {
        let (ftyp, mdat) = (mp4_box(b"ftyp", b"mp42mp42"), mp4_box(b"mdat", &[9; 30]));
        let whole = [ftyp.clone(), mdat.clone(), mp4_box(b"moov", &trak(b"vide", 160, 90))].concat();
        let short = mp4_box(b"trak", &[mp4_box(b"tkhd", &[0; 60]), mp4_box(b"mdia", &mp4_box(b"hdlr", &[&[0u8; 8][..], b"vide", &[0; 13]].concat()))].concat());
        let files = [
            ("no moov", [ftyp.clone(), mdat.clone()].concat()),
            ("cut", whole[..whole.len() - 10].to_vec()),
            ("sound alone", [ftyp.clone(), mp4_box(b"moov", &trak(b"soun", 0, 0))].concat()),
            ("short header", [ftyp.clone(), mp4_box(b"moov", &short)].concat()),
            ("nothing known", b"not a video at all, just words".to_vec()),
            ("empty", Vec::new()),
        ];
        for (what, file) in files {
            let mut f = std::io::Cursor::new(file.clone());
            assert!(!super::turn_file(&mut f, 1).unwrap(), "{what}");
            assert!(*f.get_ref() == file, "{what} written");
        }
        // A `moov` of more than 64 MB: not read (the file is empty but for its headers).
        let path = std::env::temp_dir().join(format!("eyecansee-mp4-large-{}", std::process::id()));
        let mut f = std::fs::File::options().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        std::io::Write::write_all(&mut f, &[&(65u32 << 20).to_be_bytes()[..], b"moov", &trak(b"vide", 160, 90)].concat()).unwrap();
        f.set_len(65 << 20).unwrap();
        assert!(!super::turn_file(&mut f, 1).unwrap());
        std::fs::remove_file(&path).unwrap();
    }

    /// SUBDEF (#442): of three subtitles the first two are turned off where asked, one byte each,
    /// the text of the chapters after them and the audio stay as they are. A file not as FFmpeg
    /// writes it is not touched.
    #[test]
    fn subtitles_turned_off() {
        let file = |tracks: &[Vec<u8>]| [mp4_box(b"ftyp", b"mp42mp42"), mp4_box(b"moov", &tracks.concat()), mp4_box(b"mdat", &[9; 30])].concat();
        let on = |b: &[u8]| -> Vec<u8> { b.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").map(|(at, _)| b[at + 7]).collect() };
        let off = |b: &[u8], off: &[bool]| {
            let mut f = std::io::Cursor::new(b.to_vec());
            (super::subtitles_off(&mut f, off).unwrap(), f.into_inner())
        };
        // A track header of version 1, with 64-bit times.
        let long = mp4_box(b"trak", &[mp4_box(b"tkhd", &[&[1, 0, 0, 3][..], &[0; 92]].concat()), mp4_box(b"mdia", &mp4_box(b"hdlr", &[&[0; 8][..], b"sbtl", &[0; 13]].concat()))].concat());
        let made = file(&[trak(b"vide", 64, 32), trak(b"soun", 0, 0), trak(b"sbtl", 64, 32), long, trak(b"sbtl", 64, 32), trak(b"text", 0, 0)]);
        assert_eq!(on(&made), [1, 1, 1, 3, 1, 1]);
        let (done, got) = off(&made, &[true, true, false]);
        assert_eq!((done, on(&got)), (true, vec![1, 1, 0, 2, 1, 1]));
        assert_eq!(made.iter().zip(&got).filter(|(a, b)| a != b).count(), 2, "only the two flags change");
        // The titles of the chapters copied before the subtitles are not one of them.
        let (done, got) = off(&file(&[trak(b"vide", 64, 32), trak(b"text", 0, 0), trak(b"sbtl", 64, 32), trak(b"sbtl", 64, 32)]), &[false, true]);
        assert_eq!((done, on(&got)), (true, vec![1, 1, 1, 0]));
        // A MOV's are "text", as its chapters, which come after.
        let (done, got) = off(&file(&[trak(b"vide", 64, 32), trak(b"text", 64, 32), trak(b"text", 0, 0)]), &[true]);
        assert_eq!((done, on(&got)), (true, vec![1, 0, 1]));
        let odd = mp4_box(b"trak", &[mp4_box(b"tkhd", &[0, 0, 0, 1]), mp4_box(b"mdia", &mp4_box(b"hdlr", &[&[0; 8][..], b"sbtl", &[0; 13]].concat()))].concat());
        let cases = [
            ("no moov", mp4_box(b"mdat", &[9; 30])),
            ("fragmented", file(&[trak(b"sbtl", 64, 32), mp4_box(b"mvex", &[0; 8])])),
            ("an odd header", file(&[odd])),
            ("no subtitles", video(64, 32)),
            ("cut off", made[..made.len() / 2].to_vec()),
        ];
        for (what, b) in cases {
            assert_eq!(off(&b, &[true]), (false, b.clone()), "{what}");
        }
    }

    #[test]
    fn box_headers() {
        assert_eq!(super::box_header(&mp4_box(b"ftyp", b"isomisom")), Some((*b"ftyp", 16)));
        let big = [&1u32.to_be_bytes()[..], b"mdat", &(5u64 << 32).to_be_bytes()].concat();
        assert_eq!(super::box_header(&big), Some((*b"mdat", 5 << 32)));
        assert_eq!(super::box_header(&[0, 0, 0, 3, b'x', b'x', b'x', b'x']), None);
    }

    /// Audit N07.d3: a file of boxes with nothing in them, made up, is not read box by box to its end.
    #[test]
    fn a_box_is_looked_for_among_so_many() {
        let file = [mp4_box(b"free", &[]).repeat(17), mp4_box(b"moov", &[0; 8])].concat();
        let find = |most| super::find_within(&mut std::io::Cursor::new(&file), file.len() as u64, b"moov", most).unwrap();
        assert_eq!((find(16), find(17), find(18)), (None, None, Some((17 * 8, 16))));
    }

    /// A box whose size goes round past the end of the numbers is the end of the search, not a
    /// search that starts again from the top for ever.
    #[test]
    fn a_size_that_wraps_ends_the_search() {
        let dir = std::env::temp_dir().join(format!("eyecansee-mp4-wrap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("w.mp4");
        let wrapping = [&1u32.to_be_bytes()[..], b"skip", &(u64::MAX - 15).to_be_bytes()].concat();
        std::fs::write(&path, [mp4_box(b"free", &[0; 8]), wrapping, mp4_box(b"moov", &[0; 8])].concat()).unwrap();
        let mut f = std::fs::File::open(&path).unwrap();
        let len = f.metadata().unwrap().len();
        assert_eq!(super::find_in_file(&mut f, len, b"moov").unwrap(), None);
        assert_eq!(super::find_in_file(&mut f, len, b"free").unwrap(), Some((0, 16)));
        // One that ends a few bytes before the largest number, where the next header would go past
        // it (audit 0.80.0, N07.2).
        let last = [&1u32.to_be_bytes()[..], b"skip", &(u64::MAX - 20).to_be_bytes()].concat();
        std::fs::write(&path, [mp4_box(b"free", &[0; 8]), last, mp4_box(b"moov", &[0; 8])].concat()).unwrap();
        let mut f = std::fs::File::open(&path).unwrap();
        assert_eq!(super::find_in_file(&mut f, len, b"moov").unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn preview_in_moov() {
        let jpeg = [0xFF, 0xD8, 1, 2, 3];
        let udta = mp4_box(b"udta", &mp4_box(b"thmb", &jpeg));
        let moov = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 20]), udta].concat());
        let file = [mp4_box(b"ftyp", b"isom"), mp4_box(b"free", &[0; 10]), moov.clone(), mp4_box(b"mdat", &[9; 50])].concat();
        assert_eq!(thumbnail(&file), Some(&jpeg[..]));
        // Cut inside the moov: not there.
        assert_eq!(thumbnail(&file[..30 + moov.len() / 2]), None);
        // A cover in udta/meta/ilst/covr, as DJI drones and music files have it.
        let covr = mp4_box(b"covr", &mp4_box(b"data", &[&[0, 0, 0, 13, 0, 0, 0, 0][..], &jpeg].concat()));
        let meta = mp4_box(b"meta", &[&[0u8; 4][..], &mp4_box(b"hdlr", &[0; 24]), &mp4_box(b"ilst", &covr)].concat());
        let moov = mp4_box(b"moov", &mp4_box(b"udta", &meta));
        assert_eq!(thumbnail(&[mp4_box(b"ftyp", b"isom"), moov].concat()), Some(&jpeg[..]));
        // No preview.
        assert_eq!(thumbnail(&[mp4_box(b"ftyp", b"isom"), mp4_box(b"moov", &mp4_box(b"mvhd", &[0; 20]))].concat()), None);
    }

    #[test]
    fn preview_copied() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
        let ftyp = mp4_box(b"ftyp", b"isomisom");
        let mdat = mp4_box(b"mdat", &[7; 100]);
        let trak = mp4_box(b"trak", &[1; 20]);
        let camera = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 12]), trak.clone(), mp4_box(b"udta", &mp4_box(b"thmb", &jpeg))].concat());
        let dir = std::env::temp_dir().join(format!("eyecansee-mp4-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (original, copy) = (dir.join("o.mp4"), dir.join("c.mp4"));
        // The camera's file with its moov first, the copy with moov last and a udta of FFmpeg's.
        std::fs::write(&original, [ftyp.clone(), camera.clone(), mdat.clone()].concat()).unwrap();
        let tags = mp4_box(b"udta", &mp4_box(b"meta", &[0; 10]));
        let ffmpeg = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 12]), trak.clone(), tags.clone()].concat());
        std::fs::write(&copy, [ftyp.clone(), mdat.clone(), ffmpeg.clone()].concat()).unwrap();
        assert!(super::copy_preview(&original, &copy).unwrap());
        let written = std::fs::read(&copy).unwrap();
        let moov = &written[ftyp.len() + mdat.len()..];
        let udta = super::child(super::child(moov, b"moov").unwrap(), b"udta").unwrap();
        assert!(udta.starts_with(&mp4_box(b"meta", &[0; 10])), "FFmpeg's tags kept first");
        assert_eq!(super::child(udta, b"thmb"), Some(&jpeg[..]));
        assert_eq!(&written[..ftyp.len() + mdat.len()], &[ftyp.clone(), mdat.clone()].concat()[..], "media data untouched");
        assert!(!super::copy_preview(&original, &copy).unwrap(), "only once");
        // Without a udta in the copy one is made; with moov not last nothing is done.
        std::fs::write(&copy, [ftyp.clone(), mdat.clone(), mp4_box(b"moov", &trak)].concat()).unwrap();
        assert!(super::copy_preview(&original, &copy).unwrap());
        let written = std::fs::read(&copy).unwrap();
        assert_eq!(thumbnail(&written[ftyp.len() + mdat.len()..]), Some(&jpeg[..]), "the preview is found as EyeCanSee reads it");
        std::fs::write(&copy, [ftyp.clone(), ffmpeg.clone(), mdat.clone()].concat()).unwrap();
        assert!(!super::copy_preview(&original, &copy).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Damaged videos (audit 3.18): the preview, the turn of a Motion Photo's video and the
    /// search of a box give what they can and never panic.
    #[test]
    fn damaged_videos_never_panic() {
        use crate::transform::{Op, Turn};
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
        let covr = mp4_box(b"covr", &mp4_box(b"data", &[&[0, 0, 0, 13, 0, 0, 0, 0][..], &jpeg].concat()));
        let meta = mp4_box(b"meta", &[&[0u8; 4][..], &mp4_box(b"hdlr", &[0; 24]), &mp4_box(b"ilst", &covr)].concat());
        let moov = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 20]), trak(b"vide", 160, 90), mp4_box(b"udta", &meta)].concat());
        let covered = [mp4_box(b"ftyp", b"isom"), moov, mp4_box(b"mdat", &[9; 20])].concat();
        assert_eq!(thumbnail(&covered), Some(&jpeg[..]));
        for sample in [video(160, 90), covered] {
            crate::meta_write::tests::never_panics(&sample, |b| {
                thumbnail(b);
                super::turned(b, Turn::default().then(Op::Cw));
                super::turned(b, Turn::default().then(Op::FlipH));
                let _ = super::turn_file(&mut std::io::Cursor::new(b.to_vec()), 1);
                let _ = super::find_in_file(&mut std::io::Cursor::new(b), b.len() as u64, b"udta");
            });
        }
    }

    /// A video track with the largest sizes and a matrix of the largest numbers: its corners do
    /// not fit 64 bits, nothing is turned rather than a sum that overflows (audit 3.18).
    #[test]
    fn a_matrix_too_large_is_not_turned() {
        use crate::transform::{Op, Turn};
        let mut file = video(160, 90);
        let at = file.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").nth(1).unwrap().0 + 4 + 40;
        for (i, v) in [(0, i32::MIN), (1, i32::MIN), (3, i32::MIN), (4, i32::MIN), (9, -1), (10, -1)] {
            file[at + 4 * i..at + 4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        for op in [Op::Cw, Op::FlipH] {
            assert_eq!(super::turned(&file, Turn::default().then(op)), None, "{op:?}");
        }
    }
}
