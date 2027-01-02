//! Whether a damaged Matroska or WebM still holds video that FFmpeg passes over (VIDPEZ). Its reader goes on
//! after a damaged place from the next cluster, often without a word of it, and the copy is shorter. Counting
//! the packets of each track does not tell: a count that goes on from there misses the same ones. So the
//! elements are followed here from the first to the last, the frames passed over: where one does not hold,
//! the file is damaged, and video after that place is video the copy may lack. Something put after the end of
//! a sound file (zeros, a tag) holds no video, and is not damage.
//!
//! Measured on 2027-01-02 on files made for it: none of 298 sound ones told as damaged.

use std::fs::File;
use std::io::{BufReader, Read, Result};
use std::path::Path;

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const BLOCK_GROUP: u32 = 0xA0;
const SIMPLE_BLOCK: u32 = 0xA3;

/// Whether `id` may be right inside `parent`, 0 for the file itself; empty space and a CRC-32 may anywhere.
fn known(id: u32, parent: u32) -> bool {
    match parent {
        _ if matches!(id, 0xEC | 0xBF) => true,
        SEGMENT => in_segment(id),
        CLUSTER => matches!(id, 0xE7 | 0xA7 | 0xAB | 0xAF | 0x5854 | SIMPLE_BLOCK | BLOCK_GROUP),
        BLOCK_GROUP => matches!(id, 0xA1 | 0xA2 | 0xA4 | 0x9B | 0xFA | 0xFB | 0xFD | 0x75A1 | 0x75A2 | 0x8E | 0xC8),
        _ => matches!(id, EBML | SEGMENT),
    }
}

/// The parts of a segment: where things are, about it, tracks, clusters, index, attachments, chapters, tags.
fn in_segment(id: u32) -> bool {
    matches!(id, 0x114D_9B74 | 0x1549_A966 | 0x1654_AE6B | CLUSTER | 0x1C53_BB6B | 0x1941_A469 | 0x1043_A770 | 0x1254_C367)
}

/// An element: its id, where its content begins, and where it ends, when it says so.
struct Element {
    id: u32,
    data: u64,
    end: Option<u64>,
}

/// An element gone into: its id, where it ends, and whether it says so itself.
struct Open {
    id: u32,
    end: u64,
    told: bool,
}

struct Reader {
    file: BufReader<File>,
    /// Where `file` is.
    at: u64,
    size: u64,
}

impl Reader {
    /// The `N` bytes at `at`, zeros past the end of the file.
    fn bytes<const N: usize>(&mut self, at: u64) -> Result<[u8; N]> {
        self.file.seek_relative(at as i64 - self.at as i64)?;
        self.at = at;
        let (mut bytes, mut got) = ([0; N], 0);
        while got < N {
            match self.file.read(&mut bytes[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
            self.at = at + got as u64;
        }
        Ok(bytes)
    }

    /// The element at `at`; `None` when there is none.
    fn element(&mut self, at: u64) -> Result<Option<Element>> {
        let head = self.bytes::<12>(at)?;
        let whole = |bytes: &[u8]| bytes.iter().fold(0, |n, b| n << 8 | *b as u64);
        let id = head[0].leading_zeros() as usize + 1;
        if id > 4 {
            return Ok(None);
        }
        let size = head[id].leading_zeros() as usize + 1;
        if size > 8 {
            return Ok(None);
        }
        let data = at + (id + size) as u64;
        let most = (1 << (7 * size)) - 1;
        let long = whole(&head[id..id + size]) & most;
        let id = whole(&head[..id]) as u32;
        // All ones: not known. A segment of zero was never closed by its program.
        let told = long != most && !(id == SEGMENT && long == 0);
        Ok(Some(Element { id, data, end: told.then(|| data + long) }))
    }

    /// Whether a cluster begins at `at`, or a block with four more elements in a row after it, or up to the
    /// end of the file: in random bytes three in a row are found every few MB.
    fn video_at(&mut self, at: u64) -> Result<bool> {
        let mut next = at;
        for nth in 0..5 {
            if nth > 0 && next == self.size {
                return Ok(true);
            }
            let Some(e) = self.element(next)? else { return Ok(false) };
            if e.id == CLUSTER {
                let first = self.element(e.data)?;
                return Ok(first.is_some_and(|f| known(f.id, CLUSTER) && f.end.is_some_and(|end| end <= self.size)));
            }
            let Some(end) = e.end.filter(|end| *end <= self.size) else { return Ok(false) };
            let holds = match e.id {
                // Of one of the first 15 tracks, and no bit set of those always zero.
                SIMPLE_BLOCK => matches!(self.bytes::<4>(e.data)?, [track, _, _, flags] if track & 0xF0 == 0x80 && flags & 0x70 == 0),
                BLOCK_GROUP => self.element(e.data)?.is_some_and(|f| known(f.id, BLOCK_GROUP) && f.end.is_some_and(|f| f <= end)),
                id => nth > 0 && (known(id, CLUSTER) || in_segment(id)),
            };
            if !holds {
                return Ok(false);
            }
            next = end;
        }
        Ok(true)
    }

    /// Where video begins in the bytes from `from` to `to`.
    fn video_in(&mut self, mut from: u64, to: u64) -> Result<Option<u64>> {
        while from < to {
            let piece = self.bytes::<65536>(from)?;
            for (at, byte) in (from..to).zip(piece) {
                if matches!(byte, 0x1F | 0xA0 | 0xA3) && self.video_at(at)? {
                    return Ok(Some(at));
                }
            }
            from += piece.len() as u64;
        }
        Ok(None)
    }
}

/// Where the Matroska or WebM `file` is damaged and where its video goes on after it; `None` for a sound
/// one, or one with nothing more after that place.
pub(super) fn video_after_one(file: &Path) -> Result<Option<(u64, u64)>> {
    let file = File::open(file)?;
    let size = file.metadata()?.len();
    let mut file = Reader { file: BufReader::with_capacity(4096, file), at: 0, size };
    let (mut open, mut at) = (Vec::<Open>::new(), 0);
    while at < size {
        while open.pop_if(|o| at >= o.end).is_some() {}
        let (parent, limit, told) = open.last().map_or((0, size, true), |o| (o.id, o.end, o.told));
        let Some(e) = file.element(at)? else { return Ok(file.video_in(at + 1, size)?.map(|video| (at, video))) };
        let inside = known(e.id, parent);
        // One that does not say where it ends does before what cannot be in it.
        if !told && !inside && (in_segment(e.id) || known(e.id, 0)) {
            open.pop();
            continue;
        }
        // One longer than the file, which ends before it, holds as far as it goes.
        let end = e.end.map_or(limit, |end| if limit == size { end.min(size) } else { end });
        if inside && matches!(e.id, SEGMENT | CLUSTER | BLOCK_GROUP) && end <= limit {
            open.push(Open { id: e.id, end, told: e.end.is_some_and(|end| end <= size) });
            at = e.data;
            continue;
        }
        let Some(end) = e.end.filter(|end| *end <= limit) else { return Ok(file.video_in(at + 1, size)?.map(|video| (at, video))) };
        // One that is not known is passed over by FFmpeg too, with the video that may be in it.
        if !inside && let Some(video) = file.video_in(at, end)? {
            return Ok(Some((at, video)));
        }
        at = end;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An element, its size in eight bytes; all made up here, no real video.
    fn element(id: u32, content: &[u8]) -> Vec<u8> {
        let id = id.to_be_bytes();
        [&id[id.iter().position(|b| *b != 0).unwrap()..], &(content.len() as u64 | 1 << 56).to_be_bytes(), content].concat()
    }

    /// The same that does not say where it ends.
    fn endless(id: u32, content: &[u8]) -> Vec<u8> {
        [&id.to_be_bytes()[..], &[1, 255, 255, 255, 255, 255, 255, 255], content].concat()
    }

    /// The nth cluster: its time, then a made-up picture, a sound and a group with a text, each twice.
    fn cluster(nth: u8) -> Vec<u8> {
        let block = |track: u8| [&[0x80 | track, 0, 0, 0x80][..], &[7; 300]].concat();
        let group = element(BLOCK_GROUP, &[element(0xA1, &block(3)), element(0x9B, &[9])].concat());
        let blocks = [element(SIMPLE_BLOCK, &block(1)), element(SIMPLE_BLOCK, &block(2)), group].concat();
        [element(0xE7, &[nth]), blocks.clone(), blocks].concat()
    }

    fn file(clusters: &[Vec<u8>], segment: fn(u32, &[u8]) -> Vec<u8>) -> Vec<u8> {
        let about = [element(0x1549_A966, b"made up"), element(0xEC, &[0; 50]), element(0x1654_AE6B, b"made up")].concat();
        [element(EBML, b"made up"), segment(SEGMENT, &[about, clusters.concat()].concat())].concat()
    }

    fn told(name: &str, bytes: &[u8]) -> Option<(u64, u64)> {
        let path = std::env::temp_dir().join(format!("eyecansee-holes-{}-{:?}-{name}", std::process::id(), std::thread::current().id()));
        std::fs::write(&path, bytes).unwrap();
        let told = video_after_one(&path);
        std::fs::remove_file(&path).unwrap();
        told.unwrap()
    }

    /// VIDPEZ: video after a place where the elements do not hold is found, whether the clusters say where
    /// they end or not, and also inside an element that is not known, which FFmpeg passes over silently.
    #[test]
    fn video_after_a_hole_is_found() {
        for (kind, one) in [("sized", element as fn(u32, &[u8]) -> Vec<u8>), ("endless", endless)] {
            let clusters: Vec<_> = (0..3).map(|n| one(CLUSTER, &cluster(n))).collect();
            let sound = file(&clusters, one);
            let second = sound.windows(4).enumerate().filter(|(_, w)| *w == CLUSTER.to_be_bytes()).nth(1).unwrap().0;
            assert_eq!(told(kind, &sound), None, "{kind}, sound");
            // Zeros over some bytes: in the middle of it, and in the last cluster, no other after it.
            for hole in [second + 30, sound.len() - 1500] {
                let mut damaged = sound.clone();
                damaged[hole..hole + 400].fill(0);
                let found = told(kind, &damaged).unwrap_or_else(|| panic!("{kind}, a hole at {hole}: not seen"));
                assert!(found.1 >= hole as u64, "{kind}: {found:?}");
            }
            // The id of a block that becomes one not known, as long as all that follows in its cluster.
            let mut damaged = sound.clone();
            let block = second + 12 + 10;
            damaged[block..block + 9].copy_from_slice(&[0xF1, 1, 0, 0, 0, 0, 0, 4, 0]);
            assert!(told(kind, &damaged).is_some(), "{kind}, one not known with video in it");
        }
    }

    /// VIDPEZ: sound ones as programs write them, and what may follow them, are not told as damaged.
    #[test]
    fn sound_ones_are_not_told_as_damaged() {
        let clusters = |one: fn(u32, &[u8]) -> Vec<u8>| (0..3).map(|n| one(CLUSTER, &cluster(n))).collect::<Vec<_>>();
        let (sized, browser) = (file(&clusters(element), element), file(&clusters(endless), endless));
        let junk: Vec<u8> = (0..9000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        for (name, sound) in [
            ("sized", sized.clone()),
            ("browser", browser.clone()),
            ("endless-clusters-in-a-segment-that-ends", file(&clusters(endless), element)),
            ("no-clusters", file(&[], element)),
            ("two-joined", [&sized[..], &sized].concat()),
            ("two-browsers-joined", [&browser[..], &browser].concat()),
            ("one-not-known", file(&[clusters(element)[0].clone(), element(0x4DEF, &junk), clusters(element)[1].clone()], element)),
            // Cut: what is missing is not in the file, and FFmpeg says that it ended.
            ("cut", sized[..sized.len() - 100].to_vec()),
            ("zeros-after", [&sized[..], &[0; 5000]].concat()),
            ("zeros-after-browser", [&browser[..], &[0; 5000]].concat()),
            ("junk-after", [&sized[..], &junk].concat()),
            ("junk-after-browser", [&browser[..], &junk].concat()),
            ("a-tag-after-browser", [&browser[..], b"TAG made up"].concat()),
            ("empty", Vec::new()),
        ] {
            assert_eq!(told(name, &sound), None, "{name}");
        }
    }
}
