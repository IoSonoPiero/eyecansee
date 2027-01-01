//! Tests of `mp4_data`: MP4 files made here box by box, with made-up samples.

use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use crate::mp4::tests::mp4_box;

/// A full box: version and flags, then `rest`.
fn full(kind: &[u8; 4], version: u8, flags: u32, rest: &[u8]) -> Vec<u8> {
    let vf = (u32::from(version) << 24 | flags).to_be_bytes();
    mp4_box(kind, &[&vf[..], rest].concat())
}

fn be32(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// `mvhd` (version 0) with a time scale and the next track number free.
pub(crate) fn mvhd(scale: u32, next: u32) -> Vec<u8> {
    let mut rest = be32(&[0, 0, scale, 2 * scale, 0x0001_0000]);
    rest.extend([1, 0]);
    rest.extend([0; 10 + 36 + 24]);
    rest.extend(next.to_be_bytes());
    full(b"mvhd", 0, 0, &rest)
}

/// A track: number `id`, `handler`, a sample entry of type `entry`, its duration in the movie's
/// time scale; each chunk at its offset with the sizes of its samples. `extra` boxes (`edts`,
/// `tref`) after the header.
pub(crate) struct Spec<'a> {
    pub id: u32,
    pub handler: &'a [u8; 4],
    pub entry: &'a [u8; 4],
    pub duration: u32,
    pub chunks: Vec<(u32, Vec<u32>)>,
    pub extra: Vec<Vec<u8>>,
}

pub(crate) fn trak(s: &Spec) -> Vec<u8> {
    let mut tkhd = be32(&[0, 0, s.id, 0, s.duration, 0, 0, 0, 0]);
    tkhd.extend([0; 36 + 8]);
    let mdhd = full(b"mdhd", 0, 0, &[be32(&[0, 0, 1000, s.duration]), vec![0x55, 0xC4, 0, 0]].concat());
    let hdlr = full(b"hdlr", 0, 0, &[&[0, 0, 0, 0][..], s.handler, &[0; 13]].concat());
    let entry = mp4_box(s.entry, &[0, 0, 0, 0, 0, 0, 0, 1]);
    let samples: u32 = s.chunks.iter().map(|c| c.1.len() as u32).sum();
    let runs: Vec<u32> = s.chunks.iter().enumerate().flat_map(|(i, c)| [i as u32 + 1, c.1.len() as u32, 1]).collect();
    let sizes: Vec<u32> = s.chunks.iter().flat_map(|c| c.1.clone()).collect();
    let stbl = mp4_box(
        b"stbl",
        &[
            full(b"stsd", 0, 0, &[1u32.to_be_bytes().to_vec(), entry].concat()),
            full(b"stts", 0, 0, &be32(&[1, samples, 100])),
            full(b"stsc", 0, 0, &[be32(&[s.chunks.len() as u32]), be32(&runs)].concat()),
            full(b"stsz", 0, 0, &[be32(&[0, samples]), be32(&sizes)].concat()),
            full(b"stco", 0, 0, &[be32(&[s.chunks.len() as u32]), be32(&s.chunks.iter().map(|c| c.0).collect::<Vec<_>>())].concat()),
        ]
        .concat(),
    );
    let minf = mp4_box(b"minf", &[full(b"nmhd", 0, 0, &[]), mp4_box(b"dinf", &full(b"dref", 0, 0, &[be32(&[1]), full(b"url ", 0, 1, &[])].concat())), stbl].concat());
    let mdia = mp4_box(b"mdia", &[mdhd, hdlr, minf].concat());
    mp4_box(b"trak", &[vec![full(b"tkhd", 0, 1, &tkhd)], s.extra.clone(), vec![mdia]].concat().concat())
}

/// `ftyp`, an `mdat` with `media`, then `moov` with `mvhd` and the tracks made by `traks` from
/// where `media` starts in the file.
pub(crate) fn file(media: &[u8], moov_head: Vec<u8>, traks: impl Fn(u32) -> Vec<Vec<u8>>) -> Vec<u8> {
    let ftyp = mp4_box(b"ftyp", b"isom\0\0\0\0isom");
    let start = (ftyp.len() + 8) as u32;
    let moov = mp4_box(b"moov", &[vec![moov_head], traks(start)].concat().concat());
    [ftyp, mp4_box(b"mdat", media), moov].concat()
}

/// A camera's original: video samples "VVVV" and "WW", data samples "AAA", "BBBB" (one chunk)
/// and "CCCCC", made up. Movie time scale 1000; the data track 2 refers to the video track 1
/// and to a track 7 that is not in the new file, and has an edit of 2 s.
pub(crate) fn original() -> Vec<u8> {
    let media = b"VVVVAAABBBBWWCCCCC";
    file(media, mvhd(1000, 3), |at| {
        let video = Spec { id: 1, handler: b"vide", entry: b"mp4v", duration: 2000, chunks: vec![(at, vec![4]), (at + 11, vec![2])], extra: vec![] };
        let edts = mp4_box(b"edts", &full(b"elst", 0, 0, &be32(&[1, 2000, 0, 0x0001_0000])));
        let tref = mp4_box(b"tref", &mp4_box(b"cdsc", &be32(&[1, 7])));
        let data = Spec { id: 2, handler: b"meta", entry: b"gpmd", duration: 2000, chunks: vec![(at + 4, vec![3, 4]), (at + 13, vec![5])], extra: vec![edts, tref] };
        vec![trak(&video), trak(&data)]
    })
}

/// Audit N01.d4: a new file with a second `mvhd` too short for the number it should end with, which
/// FFmpeg never writes: nothing is made of it.
#[test]
fn a_header_too_short_is_not_written() {
    let copy = [mvhd(600, 2), mp4_box(b"mvhd", &[0; 2])].concat();
    let made = std::panic::catch_unwind(|| with_tracks(&copy, &mvhd(1000, 3), &[], 0));
    assert!(matches!(made, Ok(None)), "{made:?}");
}

/// What FFmpeg makes of it: the video alone, in a movie of time scale 600, `moov` last.
fn ffmpeg_copy() -> Vec<u8> {
    file(b"VVVVWW", mvhd(600, 2), |at| vec![trak(&Spec { id: 1, handler: b"vide", entry: b"mp4v", duration: 1200, chunks: vec![(at, vec![4]), (at + 4, vec![2])], extra: vec![] })])
}

/// Two files written in a folder of their own: the original and the copy.
fn folder(what: &str, original: &[u8], copy: &[u8]) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("eyecansee-mp4-data-{what}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (o, c) = (dir.join("original.mp4"), dir.join("copy.mp4"));
    std::fs::write(&o, original).unwrap();
    std::fs::write(&c, copy).unwrap();
    (dir, o, c)
}

/// The data the track `id` of `file` points to, chunk by chunk.
pub(crate) fn samples_of(file: &[u8], id: u32) -> Option<Vec<Vec<u8>>> {
    let (_, moov) = moov_of(&mut std::io::Cursor::new(file)).unwrap()?;
    let traks = kids(&moov[8..])?;
    let (_, whole, header) = traks.into_iter().find(|(k, w, h)| k == b"trak" && track_id(&w[*h..]) == Some(id))?;
    let chunks = chunks(content(&whole[header..], &[b"mdia", b"minf", b"stbl"])?)?;
    Some(chunks.into_iter().map(|(at, size)| file[at as usize..(at + size) as usize].to_vec()).collect())
}

/// The numbers of the data tracks of `file`.
#[cfg(unix)]
pub(crate) fn data_ids(file: &[u8]) -> Vec<u32> {
    let Some((_, moov)) = moov_of(&mut std::io::Cursor::new(file)).unwrap() else { return Vec::new() };
    kids(&moov[8..]).unwrap().into_iter().filter(|(k, w, h)| k == b"trak" && is_data(&w[*h..])).filter_map(|(_, w, h)| track_id(&w[h..])).collect()
}

/// VTR, way A (Piero, 19/12): a track is a camera's data by its sample entry, for every camera
/// format exiftool reads (`QuickTimeStream.pl`); the phones' timed metadata (`mebx`, `mett`)
/// and the other tracks are not.
#[test]
fn camera_formats_exiftool_reads() {
    let made = |handler: &[u8; 4], entry: &[u8; 4]| trak(&Spec { id: 2, handler, entry, duration: 1000, chunks: vec![(0, vec![1])], extra: vec![] });
    let cameras: [(&[u8; 4], &[u8; 4]); 11] = [
        (b"meta", b"gpmd"),
        (b"meta", b"fdsc"),
        (b"meta", b"camm"),
        (b"camm", b"camm"),
        (b"meta", b"djmd"),
        (b"meta", b"dbgi"),
        (b"meta", b"rtmd"),
        (b"meta", b"CTMD"),
        (b"ctbx", b"marl"),
        (b"data", b"RVMI"),
        (b"meta", b"ssmd"),
    ];
    for (handler, entry) in cameras {
        let t = made(handler, entry);
        assert!(is_data(&t[8..]), "{}", String::from_utf8_lossy(entry));
    }
    for (handler, entry) in [(b"meta", b"mebx"), (b"meta", b"mett"), (b"sbtl", b"tx3g"), (b"vide", b"mp4v"), (b"meta", b"priv")] {
        let t = made(handler, entry);
        assert!(!is_data(&t[8..]), "{}", String::from_utf8_lossy(entry));
    }
}

/// VTR: a camera's data track copied into the new file: its samples, a new number after
/// FFmpeg's tracks, its durations in the new movie's time scale, its reference to the video.
/// What FFmpeg wrote stays as it was.
#[test]
fn data_track_copied() {
    let copy = ffmpeg_copy();
    let (dir, o, c) = folder("copied", &original(), &copy);
    assert!(has_data_tracks(&o) && !has_data_tracks(&c));
    assert_eq!(copy_data_tracks(&o, &c, &AtomicBool::new(false)).unwrap(), DataTracks::Copied);
    let made = std::fs::read(&c).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let old_moov = copy.len() - moov_of(&mut std::io::Cursor::new(&copy)).unwrap().unwrap().1.len();
    assert_eq!(made[..old_moov], copy[..old_moov], "FFmpeg's media data changed");
    let (at, moov) = moov_of(&mut std::io::Cursor::new(&made)).unwrap().unwrap();
    assert_eq!(at as usize + moov.len(), made.len(), "moov not last");
    assert_eq!(samples_of(&made, 2).unwrap(), [b"AAABBBB".to_vec(), b"CCCCC".to_vec()]);
    assert_eq!(samples_of(&made, 1).unwrap(), [b"VVVV".to_vec(), b"WW".to_vec()]);
    let moov = &moov[8..];
    let mvhd = content(moov, &[b"mvhd"]).unwrap();
    assert_eq!(u32_at(mvhd, mvhd.len() - 4), Some(3), "next track number");
    let data = kids(moov).unwrap().into_iter().filter(|k| &k.0 == b"trak").map(|(_, w, h)| &w[h..]).find(|t| is_data(t)).unwrap();
    assert_eq!(u32_at(content(data, &[b"tkhd"]).unwrap(), 20), Some(1200), "2 s in 600ths");
    assert_eq!(u32_at(content(data, &[b"edts", b"elst"]).unwrap(), 8), Some(1200));
    // Track 7 is not in the new file: only the reference to the video stays.
    assert_eq!(content(data, &[b"tref", b"cdsc"]).unwrap(), be32(&[1]));
    assert_eq!(content(data, &[b"mdia", b"minf", b"stbl", b"stsd"]).unwrap()[12..16], *b"gpmd");
}

/// Without data tracks, with a `moov` that is not last, or a fragmented original: nothing
/// written, the copy as FFmpeg made it.
#[test]
fn copy_left_as_ffmpeg_made_it() {
    let copy = ffmpeg_copy();
    let plain = file(b"VVVVWW", mvhd(1000, 2), |at| vec![trak(&Spec { id: 1, handler: b"vide", entry: b"mp4v", duration: 2000, chunks: vec![(at, vec![4]), (at + 4, vec![2])], extra: vec![] })]);
    let orig = original();
    let (at, moov) = moov_of(&mut std::io::Cursor::new(&orig)).unwrap().unwrap();
    let fragmented = [&orig[..at as usize], &make(b"moov", &[&moov[8..], &mp4_box(b"mvex", &[])].concat()).unwrap()].concat();
    let (m, _) = moov_of(&mut std::io::Cursor::new(&copy)).unwrap().unwrap();
    let moov_first = [&copy[..20], &copy[m as usize..], &copy[20..m as usize]].concat();
    for (what, o, c, want) in [("plain", &plain, &copy, DataTracks::Nothing), ("fragmented", &fragmented, &copy, DataTracks::NotWritten), ("moov-first", &orig, &moov_first, DataTracks::NotWritten)] {
        let (dir, op, cp) = folder(what, o, c);
        let r = copy_data_tracks(&op, &cp, &AtomicBool::new(false)).unwrap();
        let after = std::fs::read(&cp).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((r, &after), (want, c), "{what}");
    }
}

/// A file whose writes stop after `left` more bytes, as on a disk that fills up; making it
/// shorter frees the space again.
struct Filling {
    f: std::fs::File,
    left: usize,
}

impl Read for Filling {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.f.read(b)
    }
}

impl Seek for Filling {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.f.seek(to)
    }
}

impl Write for Filling {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.left == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"));
        }
        let n = self.f.write(&b[..b.len().min(self.left)])?;
        self.left -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.f.flush()
    }
}

impl Rewritten for Filling {
    fn set_len(&mut self, len: u64) -> std::io::Result<()> {
        if len < self.f.metadata()?.len() {
            self.left = usize::MAX;
        }
        self.f.set_len(len)
    }
}

/// `copy_data_tracks` on a disk that is full after 10 more bytes.
pub(crate) fn full_disk(original: &Path, copy: &Path, cancel: &AtomicBool) -> std::io::Result<DataTracks> {
    copy_data_tracks_with(original, copy, |path| Ok(Filling { f: std::fs::OpenOptions::new().read(true).write(true).open(path)?, left: 10 }), cancel)
}

/// The disk fills up while the data tracks are written: the copy is put back whole, as FFmpeg
/// made it, and said as not written.
#[test]
fn full_disk_puts_the_copy_back() {
    let copy = ffmpeg_copy();
    let (dir, o, c) = folder("full", &original(), &copy);
    let r = full_disk(&o, &c, &AtomicBool::new(false)).unwrap();
    let after = std::fs::read(&c).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(r, DataTracks::NotWritten);
    assert_eq!(after, copy);
}

/// Cancel, pressed with the copy already begun: for the tests of the jobs that copy the tracks.
#[cfg(unix)]
pub(crate) fn cancelled(original: &Path, copy: &Path, cancel: &AtomicBool) -> std::io::Result<DataTracks> {
    cancel.store(true, Ordering::Relaxed);
    copy_data_tracks(original, copy, cancel)
}

/// Audit V.1 of the 0.80.0: Cancel pressed while the data tracks are written, after the first
/// chunk of two: the second is not, and the copy is put back whole.
#[test]
fn cancel_stops_the_copy() {
    static CANCEL: AtomicBool = AtomicBool::new(false);
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    /// Cancel is pressed at the second write: the header of `mdat`, then the first chunk.
    struct Pressed(std::fs::File);
    impl Read for Pressed {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(b)
        }
    }
    impl Seek for Pressed {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(to)
        }
    }
    impl Write for Pressed {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if WRITES.fetch_add(1, Ordering::Relaxed) == 1 {
                CANCEL.store(true, Ordering::Relaxed);
            }
            self.0.write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }
    impl Rewritten for Pressed {
        fn set_len(&mut self, len: u64) -> std::io::Result<()> {
            self.0.set_len(len)
        }
    }
    let copy = ffmpeg_copy();
    let (dir, o, c) = folder("cancel", &original(), &copy);
    let r = copy_data_tracks_with(&o, &c, |path| Ok(Pressed(std::fs::OpenOptions::new().read(true).write(true).open(path)?)), &CANCEL);
    let after = (std::fs::read(&o).unwrap(), std::fs::read(&c).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(r.map_err(|e| e.kind()), Err(std::io::ErrorKind::Interrupted));
    // The header, the first chunk, then `moov` put back.
    assert_eq!(WRITES.load(Ordering::Relaxed), 3, "written on after Cancel");
    assert!(after == (original(), copy), "the original touched, or the copy not put back");
}

/// Audit V.1 of the 0.80.0: a table made to repeat the same bytes of the original a thousand
/// times, or whose sizes pass a u64: refused before the copy is even opened.
#[test]
fn more_than_the_original_is_not_written() {
    let gps = |id, chunks| Spec { id, handler: b"meta", entry: b"gpmd", duration: 2000, chunks, extra: vec![] };
    let repeated = file(&[7; 10_000], mvhd(1000, 3), |_| vec![trak(&gps(2, vec![(0, vec![10_000]); 1000]))]);
    // One chunk of 2^32 - 1 samples of 2^32 - 1 bytes, twice.
    let huge = |id| {
        let mut t = trak(&gps(id, vec![(0, vec![1])]));
        let mut put = |kind: &[u8; 4], at: usize, v: &[u32]| {
            let from = t.windows(4).position(|w| w == kind).unwrap() + at;
            t[from..from + 4 * v.len()].copy_from_slice(&be32(v));
        };
        put(b"stsz", 8, &[u32::MAX, u32::MAX]);
        put(b"stsc", 16, &[u32::MAX]);
        t
    };
    let overflowing = file(b"made up", mvhd(1000, 4), |_| vec![huge(2), huge(3)]);
    for (what, original) in [("repeated", repeated), ("overflowing", overflowing)] {
        let (_, moov) = moov_of(&mut std::io::Cursor::new(&original)).unwrap().unwrap();
        assert!(data_tracks(&moov[8..]).is_some_and(|t| !t.is_empty()), "{what}: refused for its table, not for its sum");
        let copy = ffmpeg_copy();
        let (dir, o, c) = folder(what, &original, &copy);
        let r = copy_data_tracks_with::<std::fs::File>(&o, &c, |_| panic!("the copy opened"), &AtomicBool::new(false));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.unwrap(), DataTracks::NotWritten, "{what}");
    }
}

/// The sizes of the chunks: samples of one size for all, runs of chunks, tables that do not add up.
#[test]
fn chunk_sizes() {
    let stbl = |stsc: &[u32], stsz: &[u32], stco: &[u32]| [full(b"stsc", 0, 0, &be32(stsc)), full(b"stsz", 0, 0, &be32(stsz)), full(b"stco", 0, 0, &be32(stco))].concat();
    // Chunks 1-2 of two samples, from chunk 3 on of one; every sample of 10 bytes.
    let s = stbl(&[2, 1, 2, 1, 3, 1, 1], &[10, 6], &[4, 100, 200, 300, 400]);
    assert_eq!(chunks(&s), Some(vec![(100, 20), (200, 20), (300, 10), (400, 10)]));
    // One sample more than the table has: not read.
    assert_eq!(chunks(&stbl(&[1, 1, 2, 1], &[10, 1], &[1, 100])), None);
    // A run that starts after the first chunk.
    assert_eq!(chunks(&stbl(&[1, 2, 1, 1], &[10, 1], &[1, 100])), None);
    // Without a chunk table.
    assert_eq!(chunks(&full(b"stsz", 0, 0, &be32(&[0, 0]))), None);
}

/// A camera's data track put into the MP4 or MOV `file`, made by FFmpeg with `moov` last: its
/// samples in an `mdat` of their own before `moov`, in one chunk, as a GoPro's GPS (`gpmd`)
/// would be; the samples are made up. Only for the tests with FFmpeg, which run on Unix.
#[cfg(unix)]
pub(crate) fn put_data_track(file: &Path, samples: &[&[u8]]) {
    put_meta_track(file, samples, b"gpmd");
}

/// `put_data_track` with a sample entry of type `entry`: `mebx` for a phone's timed metadata.
#[cfg(unix)]
pub(crate) fn put_meta_track(file: &Path, samples: &[&[u8]], entry: &[u8; 4]) {
    let b = std::fs::read(file).unwrap();
    let (at, moov) = moov_of(&mut std::io::Cursor::new(&b)).unwrap().unwrap();
    assert_eq!(at as usize + moov.len(), b.len(), "moov is not last");
    let moov = &moov[8..];
    let mvhd = content(moov, &[b"mvhd"]).unwrap();
    let id = u32_at(mvhd, mvhd.len() - 4).unwrap();
    let scale = timescale(moov).unwrap();
    let sizes = samples.iter().map(|s| s.len() as u32).collect();
    let data = trak(&Spec { id, handler: b"meta", entry, duration: scale, chunks: vec![(at as u32 + 8, sizes)], extra: vec![] });
    let head = replaced(moov, b"mvhd", |c| make(b"mvhd", &[&c[..c.len() - 4], &(id + 1).to_be_bytes()].concat())).unwrap();
    let made = [&b[..at as usize], &mp4_box(b"mdat", &samples.concat()), &make(b"moov", &[head, data].concat()).unwrap()].concat();
    std::fs::write(file, made).unwrap();
}

/// The samples of the data tracks of the MP4 or MOV `file`, chunk by chunk, track by track.
#[cfg(unix)]
pub(crate) fn data_of(file: &Path) -> Vec<Vec<Vec<u8>>> {
    let b = std::fs::read(file).unwrap();
    data_ids(&b).into_iter().map(|id| samples_of(&b, id).unwrap()).collect()
}
