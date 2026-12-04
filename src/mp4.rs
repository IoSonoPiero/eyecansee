//! The preview some cameras store inside their MP4 files, which gives a thumbnail without opening
//! the video: `moov/udta/thmb` (a dashcam) or the standard cover
//! `moov/udta/meta/ilst/covr` (DJI Mini 4 Pro: 1280×720, ~625 KB; music and films too). 2026-10-27.
//! Also the video of a Motion Photo shown turned with its photo (`turned`, #54).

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

/// Offset and size of the top-level box `kind` of a file, reading only the headers.
fn find_in_file(f: &mut (impl std::io::Read + std::io::Seek), len: u64, kind: &[u8; 4]) -> std::io::Result<Option<(u64, u64)>> {
    use std::io::SeekFrom;
    let mut at = 0;
    while at + 8 <= len {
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
fn read_at(f: &mut (impl std::io::Read + std::io::Seek), at: u64, size: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::SeekFrom;
    if size > 64 << 20 {
        return Ok(None);
    }
    let mut b = vec![0; size as usize];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut b)?;
    Ok(Some(b))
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
    let mut o = std::fs::File::open(original)?;
    let len = o.metadata()?.len();
    let Some((at, size)) = find_in_file(&mut o, len, b"moov")? else { return Ok(false) };
    let Some(thmb) = read_at(&mut o, at, size)?.and_then(|m| thmb_box(m.get(8..)?)) else { return Ok(false) };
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

/// `video` (a whole MP4 or MOV, the video of a Motion Photo) shown turned by `turn` as its
/// photo is: the display matrix in the `tkhd` of each video track changed, nothing encoded again
/// (#54). `None` without a video track to change.
pub fn turned(video: &[u8], turn: crate::transform::Turn) -> Option<Vec<u8>> {
    // Display coordinates (y down), a point as a row: p' = p·M. Flip x, then clockwise quarters.
    let (flip, quarter) = turn.parts();
    let mut t: [[i64; 2]; 2] = if flip { [[-1, 0], [0, 1]] } else { [[1, 0], [0, 1]] };
    for _ in 0..quarter {
        t = [[-t[0][1], t[0][0]], [-t[1][1], t[1][0]]];
    }
    let mut out = video.to_vec();
    let (_, ms, me) = *boxes(video, 0, video.len()).iter().find(|b| &b.0 == b"moov")?;
    let mut done = false;
    for (_, ts, te) in boxes(video, ms, me).into_iter().filter(|b| &b.0 == b"trak") {
        let inside = boxes(video, ts, te);
        let hdlr = inside.iter().filter(|b| &b.0 == b"mdia").flat_map(|&(_, s, e)| boxes(video, s, e)).find(|b| &b.0 == b"hdlr");
        let Some(&(_, s, _)) = inside.iter().find(|b| &b.0 == b"tkhd") else { continue };
        if hdlr.and_then(|(_, hs, _)| video.get(hs + 8..hs + 12)) != Some(b"vide") {
            continue;
        }
        // The matrix after version 0's 32-bit or version 1's 64-bit times; width and height after it.
        let m = s + if video.get(s)? == &1 { 52 } else { 40 };
        let get = |i: usize| -> Option<i64> { Some(i32::from_be_bytes(video.get(m + 4 * i..m + 4 * i + 4)?.try_into().ok()?) as i64) };
        let (a, b, c, d) = (get(0)?, get(1)?, get(3)?, get(4)?);
        let (w, h) = (get(9)? as u32 as i64, get(10)? as u32 as i64);
        let (a, b, c, d) = (a * t[0][0] + b * t[1][0], a * t[0][1] + b * t[1][1], c * t[0][0] + d * t[1][0], c * t[0][1] + d * t[1][1]);
        // Moved back to start at 0, 0 (16.16, as the sizes). Corners that do not fit 64 bits (a
        // damaged track): nothing turned.
        let corner = |x: i64, y: i64| Some((x.checked_mul(a)?.checked_add(y.checked_mul(c)?)? >> 16, x.checked_mul(b)?.checked_add(y.checked_mul(d)?)? >> 16));
        let corners = [corner(0, 0)?, corner(w, 0)?, corner(0, h)?, corner(w, h)?];
        let (tx, ty) = (-corners.iter().map(|p| p.0).min()?, -corners.iter().map(|p| p.1).min()?);
        for (i, v) in [(0, a), (1, b), (3, c), (4, d), (6, tx), (7, ty)] {
            out[m + 4 * i..m + 4 * i + 4].copy_from_slice(&i32::try_from(v).ok()?.to_be_bytes());
        }
        done = true;
    }
    done.then_some(out)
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

    /// A track: `tkhd` version 0 with the identity matrix and `w` × `h`, `hdlr` of `handler`.
    fn trak(handler: &[u8; 4], w: u32, h: u32) -> Vec<u8> {
        let one = 1u32 << 16;
        let matrix: Vec<u8> = [one, 0, 0, 0, one, 0, 0, 0, 1 << 30].iter().flat_map(|v| v.to_be_bytes()).collect();
        let tkhd = [&[0u8; 40][..], &matrix, &(w << 16).to_be_bytes(), &(h << 16).to_be_bytes()].concat();
        let hdlr = [&[0u8; 8][..], handler, &[0; 13]].concat();
        mp4_box(b"trak", &[mp4_box(b"tkhd", &tkhd), mp4_box(b"mdia", &mp4_box(b"hdlr", &hdlr))].concat())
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

    #[test]
    fn box_headers() {
        assert_eq!(super::box_header(&mp4_box(b"ftyp", b"isomisom")), Some((*b"ftyp", 16)));
        let big = [&1u32.to_be_bytes()[..], b"mdat", &(5u64 << 32).to_be_bytes()].concat();
        assert_eq!(super::box_header(&big), Some((*b"mdat", 5 << 32)));
        assert_eq!(super::box_header(&[0, 0, 0, 3, b'x', b'x', b'x', b'x']), None);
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
