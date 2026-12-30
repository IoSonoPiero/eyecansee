//! What a RAW file declares in the parts rawler 0.8.0 reads to open it, checked before it does:
//! rawler sets aside the memory of a field for the count written there (32 bits, up to 32 GB)
//! before it looks whether the file has the bytes, and follows for ever a length or a directory
//! that takes it back to where it was. Read here as rawler reads them: the directories of a TIFF and
//! those right below them (and the two TIFF parts of a RAF), the maker note of a Phase One or Leaf,
//! the boxes of a CR3 with their tables and TIFF parts, the blocks of an MRW, the heaps of a CRW.
//! Not read here: the other maker notes, and an ICC profile, which rawler takes for a directory
//! too: a good one would declare nonsense.

use rawler::formats::bmff::ext_cr3::cr3desc::Cr3DescBox;

use crate::binary::{u16_at, u32_at};

/// What a file may ask for however short it is: a file can be given here cut, its first part alone.
const LEAST: u64 = 256 << 20;
/// What a directory, an entry or a box takes besides its data, about: it also ends the directories
/// that go round in a circle, which rawler would follow for ever.
const EACH: u64 = 128;

/// The file asks for more than `sane` allows, or for what rawler cannot read and would not come
/// back from.
struct TooMuch;

/// The bytes rawler may still ask for.
struct Left(u64);

impl Left {
    fn take(&mut self, bytes: u64) -> Result<(), TooMuch> {
        self.0 = self.0.checked_sub(bytes.max(EACH)).ok_or(TooMuch)?;
        Ok(())
    }
}

/// Are the counts of the file ones it can have? All it asks for together, against four times its
/// length: the fields of a real file do not overlap, and take less than the file.
pub(crate) fn sane(bytes: &[u8]) -> bool {
    let mut left = Left((bytes.len() as u64).saturating_mul(4).max(LEAST));
    let read = if bytes.starts_with(b"\0MRM") {
        mrw(bytes, &mut left)
    } else if bytes.starts_with(b"FUJIFILM") {
        // Where the EXIF (in a JPEG, after 12 bytes) and the directory of the sensor are.
        [(84, 12), (100, 0)].into_iter().try_for_each(|(at, more)| {
            let base = u64::from(u32_at(bytes, at, false).unwrap_or(0)) + more;
            tiff(bytes.get(base as usize..).unwrap_or(&[]), base, &mut left).map(|_| ())
        })
    } else if bytes.get(6..14) == Some(b"HEAPCCDR") {
        heap(bytes, u32_at(bytes, 2, true).unwrap_or(0) as usize, bytes.len(), 1, &mut left)
    } else {
        boxes(bytes, 0, bytes.len(), 0, &mut left)
            .and_then(|()| tiff(bytes, 0, &mut left))
            .and_then(|phase_one| if phase_one { phase_one_note(bytes, &mut left) } else { Ok(()) })
    };
    read.is_ok()
}

/// The blocks of a Minolta MRW (name, length, data) after its header of 8 bytes, and the
/// directory in the last block TTW. One whose length goes round to nothing in 32 bits is read by
/// rawler for ever; past the end of the file it panics.
fn mrw(bytes: &[u8], left: &mut Left) -> Result<(), TooMuch> {
    let length = |at| u32_at(bytes, at, false).and_then(|len| len.checked_add(8)).map(|len| len as usize).ok_or(TooMuch);
    let (end, mut at, mut tiff) = (length(4)?, 8, 0);
    while at + 20 < end {
        if bytes.get(at..at + 4) == Some(b"\0TTW") {
            tiff = at + 8;
        }
        at += length(at + 4)?;
    }
    let tiff = Tiff { bytes: bytes.get(tiff..).unwrap_or(&[]), little: false, base: 0 };
    tiff.directory(8, left, |_, _, _, _| {}).map(|_| ())
}

/// The heap of a Canon CRW from `start` to `end`, and those in it, 10 deep as rawler goes: the
/// last 4 bytes say where its records are, a count of them, then 10 bytes each (type, length,
/// place). rawler copies the data of each, and panics where the file does not have them.
fn heap(bytes: &[u8], start: usize, end: usize, depth: usize, left: &mut Left) -> Result<(), TooMuch> {
    let number = |at| u32_at(bytes, at, true).map(|n| n as usize).ok_or(TooMuch);
    let table = start + number(end.checked_sub(4).ok_or(TooMuch)?)?;
    let count = usize::from(u16_at(bytes, table, true).ok_or(TooMuch)?);
    for record in (0..count).map(|i| table + 2 + 10 * i) {
        let kind = u16_at(bytes, record, true).ok_or(TooMuch)?;
        let (at, size) = match kind & 0xC000 {
            0 => (start + number(record + 6)?, number(record + 2)?),
            0x4000 => (record + 2, 8),
            // rawler leaves out the whole heap.
            _ => return Ok(()),
        };
        left.take(size as u64)?;
        if bytes.get(at..at + size).is_none() {
            return Err(TooMuch);
        }
        if matches!(kind & 0x3800, 0x2800 | 0x3000) && depth < 10 {
            heap(bytes, at, at + size, depth + 1, left)?;
        }
    }
    Ok(())
}

/// The directories of a TIFF that starts at `base` in its file, one after the other: is it of a
/// Phase One or a Leaf?
fn tiff(bytes: &[u8], base: u64, left: &mut Left) -> Result<bool, TooMuch> {
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Ok(false),
    };
    // TIFF, Panasonic, Olympus, OM System.
    if !matches!(u16_at(bytes, 2, little), Some(42 | 85 | 21330 | 20306)) {
        return Ok(false);
    }
    let tiff = Tiff { bytes, little, base };
    let mut phase_one = false;
    let mut next = u32_at(bytes, 4, little).unwrap_or(0);
    while next != 0 {
        let mut below = Vec::new();
        next = tiff.directory(next, left, |tag, kind, data, at| match tag {
            0x10F => phase_one |= data.starts_with(b"Phase One") || data.starts_with(b"Leaf"),
            // The directories below: SubIFDs, Exif, GPS, Kodak's, Fujifilm's.
            0x14A | 0x8769 | 0x8825 | 33424 | 0xF000 => match kind {
                4 => below.extend((0..data.len() / 4).filter_map(|i| u32_at(data, i * 4, little))),
                7 => below.push(at as u32),
                // A type rawler does not know: the first byte (13 is one, where it is wrong).
                0 | 13.. => below.extend(data.first().map(|b| u32::from(*b))),
                _ => {}
            },
            _ => {}
        })?;
        for at in below {
            tiff.directory(at, left, |_, _, _, _| {})?;
        }
    }
    Ok(phase_one)
}

/// A TIFF, from its first byte, which is at `base` in the file.
struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
    base: u64,
}

impl Tiff<'_> {
    /// A directory: `field` gets the tag, type, data and place of each entry whose data the file
    /// has. Where the next directory is, read where rawler's reader is left: after the last entry,
    /// or after the fifth in a row it could not read; 0 if that one's data are past the end, as the
    /// reader is then there.
    fn directory(&self, at: u32, left: &mut Left, mut field: impl FnMut(u16, u16, &[u8], usize)) -> Result<u32, TooMuch> {
        /// The last place rawler can go to: its places are of 32 bits, from the start of the file.
        const LAST: u64 = u32::MAX as u64;
        let &Tiff { bytes, little, base } = self;
        left.take(EACH)?;
        // rawler reads no more entries than these.
        let count = usize::from(u16_at(bytes, at as usize, little).unwrap_or(0)).min(4096);
        let mut entry = at as usize + 2;
        // Past the last place rawler goes round to the start of the file: no real one does.
        if (count > 0 || base > 0) && base + (entry + 12 * count) as u64 > LAST {
            return Err(TooMuch);
        }
        let (mut at_end, mut unread) = (false, 0);
        for _ in 0..count {
            let (Some(tag), Some(kind), Some(items)) = (u16_at(bytes, entry, little), u16_at(bytes, entry + 2, little), u32_at(bytes, entry + 4, little)) else { return Ok(0) };
            let size = u64::from(items) * [1, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8].get(usize::from(kind)).unwrap_or(&1);
            left.take(size)?;
            let data_at = if size <= 4 { entry + 8 } else { u32_at(bytes, entry + 8, little).unwrap_or(u32::MAX) as usize };
            // rawler does not go to a place like this (Olympus E-P2): its reader stays where it was.
            let nowhere = size > 4 && (data_at as u64 == LAST || base + data_at as u64 > LAST);
            let data = bytes.get(data_at..).and_then(|b| b.get(..usize::try_from(size).ok()?)).filter(|_| !nowhere);
            if let Some(data) = data {
                field(tag, kind, data, data_at);
            }
            at_end = data.is_none() && !nowhere;
            unread = if data.is_some() { 0 } else { unread + 1 };
            entry += 12;
            if unread == 5 {
                break;
            }
        }
        Ok(if at_end { 0 } else { u32_at(bytes, entry, little).unwrap_or(0) })
    }
}

/// The maker note of a Phase One or Leaf: entries of 16 bytes (tag, type, length, place), as many
/// as it says (see `raw_size`), and the texts (type 1) of the length each says.
fn phase_one_note(bytes: &[u8], left: &mut Left) -> Result<(), TooMuch> {
    let Some(at) = u32_at(bytes, 16, true).map(|at| at as usize + 8) else { return Ok(()) };
    let count = u32_at(bytes, at, true).unwrap_or(0);
    left.take(u64::from(count) * 16)?;
    let entries = bytes.get(at + 8..).unwrap_or(&[]).as_chunks::<16>().0;
    let number = |entry: &[u8], at| u32_at(entry, at, true).unwrap_or(0);
    // Not the sensor's correction (0x110), whose data rawler leaves where it is.
    entries.iter().take(count as usize).filter(|e| number(*e, 4) == 1 && number(*e, 0) != 0x110).try_for_each(|e| left.take(number(e, 8).into()))
}

/// The boxes of a CR3 from `at` to `end`: the tables of the samples and Canon's TIFF parts.
/// `depth`: how many boxes these are in.
fn boxes(bytes: &[u8], mut at: usize, end: usize, depth: usize, left: &mut Left) -> Result<(), TooMuch> {
    /// How deep Canon's box in `moov` counts, as `stsd` does.
    const CANON: usize = 6;
    /// The boxes that hold others: how deep rawler looks for each, and the bytes before the first
    /// one in it.
    const HOLD: [(usize, &[u8], usize); 9] =
        [(0, b"moov", 0), (1, b"trak", 0), (2, b"mdia", 0), (3, b"minf", 0), (4, b"stbl", 0), (5, b"stsd", 8), (CANON, b"CRAW", 82), (CANON, b"CCTP", 12), (CANON + 1, b"CDI1", 4)];
    while at < end {
        left.take(EACH)?;
        let (Some(size), Some(name)) = (u32_at(bytes, at, false), bytes.get(at + 4..at + 8)) else { return Ok(()) };
        let (mut data, mut size) = (at + 8, u64::from(size));
        if size == 1 {
            let Some(long) = bytes.get(data..data + 8).and_then(|b| b.try_into().ok()) else { return Ok(()) };
            (data, size) = (data + 8, u64::from_be_bytes(long));
        }
        // A length that goes round takes rawler back.
        let stop = usize::try_from(size).ok().and_then(|s| at.checked_add(s)).ok_or(TooMuch)?;
        // Shorter than its own header: in another box rawler may read it again for ever.
        if depth > 0 && stop < data {
            return Err(TooMuch);
        }
        // The items of a table, of `each` bytes in memory, counted `skip` bytes into its data.
        let table = |skip: usize, each: u64| u64::from(u32_at(bytes, data + skip, false).unwrap_or(0)) * each;
        match name {
            b"stsz" => left.take(table(8, 4))?,
            b"stsc" => left.take(table(4, 16))?,
            b"stts" | b"co64" => left.take(table(4, 8))?,
            b"CTMD" => left.take(table(8, 8))?,
            b"CNOP" => left.take(stop.saturating_sub(data) as u64)?,
            b"CMT1" | b"CMT2" | b"CMT3" | b"CMT4" => {
                left.take(stop.saturating_sub(data) as u64)?;
                tiff(bytes.get(data..stop).unwrap_or(&[]), 0, left)?;
            }
            b"uuid" if depth == 1 => {
                if bytes.get(data..data + 16) != Some(&Cr3DescBox::UUID) {
                    // rawler goes on with what is in it.
                    at = data + 16;
                    continue;
                }
                boxes(bytes, data + 16, stop, CANON, left)?;
            }
            _ => {
                if let Some((.., before)) = HOLD.iter().find(|h| (h.0, h.1) == (depth, name)) {
                    boxes(bytes, data + before, stop, depth + 1, left)?;
                }
            }
        }
        // On the outside rawler stops by itself.
        if stop <= at {
            return Ok(());
        }
        at = stop;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw_size::tests::directory;

    const HEAD: &[u8] = b"II*\0\x08\0\0\0";
    /// The most a count can say.
    const MANY: u32 = u32::MAX;

    /// A TIFF of one directory at 8.
    fn one(entries: &[(u16, u16, u32, u32)], next: u32) -> Vec<u8> {
        [HEAD, &directory(entries, next)].concat()
    }

    /// A field that says 32 GB in a file of 26 bytes: refused before rawler asks for them; so in
    /// the directory below, and in the next one. A field past the end of a file cut short is not
    /// refused, nor one with no sane place (Olympus E-P2).
    #[test]
    fn fields() {
        let huge = one(&[(0x9999, 5, MANY, 0)], 0);
        let (opened, most) = crate::test_alloc::peak(|| crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(&huge)).is_ok());
        assert!(!opened && most < 64 << 20, "{most} bytes held");
        for tag in [0x14A, 0x8769, 0x8825] {
            let below = [one(&[(tag, 4, 1, 26)], 0), directory(&[(0x9999, 2, MANY, 0)], 0)].concat();
            assert!(!sane(&below), "{tag:x}");
        }
        assert!(!sane(&[one(&[(0x100, 4, 1, 1)], 26), directory(&[(0x9999, 12, MANY, 0)], 0)].concat()));
        assert!(sane(&one(&[(0x100, 4, 1, 1), (0x9999, 7, 20 << 20, 200)], 0)));
        assert!(sane(&one(&[(0x9999, 7, 5, MANY)], 0)));
        assert!(sane(b"") && sane(b"II*\0") && sane(HEAD) && sane(b"II*\0\x08\0\0\0\xFF\xFF"));
    }

    /// Directories that go round in a circle, which rawler follows for ever, and many fields that
    /// share the same bytes.
    #[test]
    fn circle_and_overlap() {
        assert!(!sane(&one(&[(0x100, 4, 1, 1)], 8)));
        let mut shared = one(&vec![(0x9999, 7, 1 << 20, 0); 300], 0);
        // Without those bytes rawler gives up at the fifth.
        assert!(sane(&shared));
        shared.resize(1 << 20, 0);
        assert!(!sane(&shared));
        // As many of the same length in a file that has them all.
        shared.resize(310 << 20, 0);
        assert!(sane(&shared));
    }

    /// The two parts of a RAF.
    #[test]
    fn raf_parts() {
        let raf = |exif: &[u8], sensor: &[u8]| {
            let mut out = b"FUJIFILM".to_vec();
            out.resize(84, 0);
            out.extend(200u32.to_be_bytes());
            out.resize(100, 0);
            out.extend(400u32.to_be_bytes());
            out.resize(212, 0);
            out.extend(exif);
            out.resize(400, 0);
            out.extend(sensor);
            out
        };
        let (good, bad) = (one(&[(0x100, 4, 1, 1)], 0), one(&[(0x9999, 4, MANY, 0)], 0));
        assert!(sane(&raf(&good, &good)) && sane(&raf(b"", b"")));
        assert!(!sane(&raf(&bad, &good)) && !sane(&raf(&good, &bad)));
        // The sensor's sizes are in the directory below the second part.
        assert!(!sane(&raf(&good, &[one(&[(0xF000, 4, 1, 26)], 0), directory(&[(0x9999, 4, MANY, 0)], 0)].concat())));
    }

    /// The maker note of a Phase One: its entries, and a text among them. In a file of another
    /// maker those bytes are something else.
    #[test]
    fn phase_one() {
        let file = |make: &[u8], count: u32, entry: [u32; 4]| {
            let mut out = b"II*\0\x20\0\0\0".to_vec();
            out.resize(16, 0);
            // The note's directory, from byte 8.
            out.extend(92u32.to_le_bytes());
            out.resize(32, 0);
            out.extend(directory(&[(0x10F, 2, make.len() as u32, 60)], 0));
            out.resize(60, 0);
            out.extend(make);
            out.resize(100, 0);
            out.extend(count.to_le_bytes());
            out.extend([0; 4]);
            out.extend(entry.iter().flat_map(|v| v.to_le_bytes()));
            out
        };
        for make in [&b"Phase One A/S\0"[..], b"Leaf\0"] {
            assert!(sane(&file(make, 1, [0x108, 4, 4, 100])));
            assert!(!sane(&file(make, MANY, [0x108, 4, 4, 100])));
            assert!(!sane(&file(make, 1, [0x999, 1, MANY, 0])));
            assert!(sane(&file(make, 1, [0x110, 1, MANY, 0])));
        }
        assert!(sane(&file(b"Not a real maker\0", MANY, [0; 4])));
    }

    /// The tables of a CR3, in their boxes, and its TIFF parts.
    #[test]
    fn cr3() {
        let boxed = |name: &[u8], data: &[u8]| [&(data.len() as u32 + 8).to_be_bytes()[..], name, data].concat();
        let samples = |inside: &[u8]| [&b"trak"[..], b"mdia", b"minf", b"stbl"].iter().rev().fold(inside.to_vec(), |data, name| boxed(name, &data));
        let file = |inside: &[u8]| [boxed(b"ftyp", b"crx \0\0\0\x01crx "), boxed(b"moov", inside)].concat();
        let table = |zeros: usize, count: u32| [&vec![0; zeros][..], &count.to_be_bytes()].concat();
        for (name, zeros) in [(b"stsz", 8), (b"stsc", 4), (b"stts", 4), (b"co64", 4)] {
            assert!(sane(&file(&samples(&boxed(name, &table(zeros, 3))))));
            assert!(!sane(&file(&samples(&boxed(name, &table(zeros, MANY))))), "{name:?}");
        }
        let records = |count| boxed(b"stsd", &[&[0; 8][..], &boxed(b"CTMD", &table(8, count))].concat());
        assert!(sane(&file(&samples(&records(3)))) && !sane(&file(&samples(&records(MANY)))));
        let canon = |part: &[u8]| boxed(b"uuid", &[&Cr3DescBox::UUID[..], part].concat());
        assert!(sane(&file(&canon(&boxed(b"CMT1", &one(&[(0x100, 4, 1, 1)], 0))))));
        assert!(!sane(&file(&canon(&boxed(b"CMT2", &one(&[(0x9999, 4, MANY, 0)], 0))))));
        // A part that says it is 1 TB.
        let long = [&1u32.to_be_bytes()[..], b"CMT3", &(1u64 << 40).to_be_bytes()].concat();
        assert!(!sane(&file(&canon(&long))));
        // A picture's data cut short.
        assert!(sane(&[&file(&[])[..], &0x7FFF_FFFFu32.to_be_bytes(), b"mdat"].concat()));
    }

    /// A box of `data`, whatever its length.
    fn boxed(name: &[u8], data: &[u8]) -> Vec<u8> {
        [&(data.len() as u32 + 8).to_be_bytes()[..], name, data].concat()
    }

    /// Boxes whose length takes rawler back to where it was, which it reads for ever, one more in
    /// memory each time: in each of the boxes that hold others, made up here of a few bytes. The
    /// first of them, 16 bytes in all, refused before rawler is asked.
    #[test]
    fn boxes_that_go_nowhere() {
        let nowhere = |size: u32| [&size.to_be_bytes()[..], b"xxxx"].concat();
        let file = boxed(b"moov", &nowhere(0));
        assert!(file.len() == 16 && !sane(&file));
        assert!(crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(&file)).is_err());
        // The boxes around each place, from the outside, with what each has before the first in it.
        let sample: [(&[u8], usize); 5] = [(b"trak", 0), (b"mdia", 0), (b"minf", 0), (b"stbl", 0), (b"stsd", 8)];
        let canon: (&[u8], usize) = (b"uuid", 16);
        let mut places: Vec<Vec<(&[u8], usize)>> = (0..=sample.len()).map(|n| sample[..n].to_vec()).collect();
        let [craw, cdi1, cctp]: [(&[u8], usize); 3] = [(b"CRAW", 82), (b"CDI1", 4), (b"CCTP", 12)];
        places.push([&sample[..], &[craw]].concat());
        places.push([&sample[..], &[craw, cdi1]].concat());
        places.extend([vec![canon], vec![canon, cctp]]);
        for place in places {
            let file = |inside: &[u8]| {
                let held = place.iter().rev().fold(inside.to_vec(), |data, &(name, before)| {
                    let before = if name == b"uuid" { Cr3DescBox::UUID.to_vec() } else { vec![0; before] };
                    boxed(name, &[before, data].concat())
                });
                boxed(b"moov", &held)
            };
            for size in [0, 2, 7] {
                assert!(!sane(&file(&nowhere(size))), "{size} in {place:?}");
            }
            assert!(sane(&file(&nowhere(8))), "{place:?}");
        }
        // A box of another maker's in `moov`: rawler reads what is in it as if it were beside it.
        let other = boxed(b"uuid", &[&[7; 16][..], &nowhere(0)].concat());
        assert!(!sane(&boxed(b"moov", &other)));
        // On the outside, a length of 64 bits that goes round to the first box.
        let long = |size: u64| [&1u32.to_be_bytes()[..], b"xxxx", &size.to_be_bytes()].concat();
        assert!(!sane(&[long(16), long(16u64.wrapping_neg())].concat()));
        // There a box of no length stops rawler by itself.
        assert!(sane(&nowhere(0)) && sane(&[boxed(b"free", &[]), nowhere(0)].concat()));
    }

    /// After five fields in a row it cannot read, rawler takes the next four bytes for the place of
    /// the next directory: here one that goes round in a circle. Fields past the end of the file
    /// leave it at the end, with no next directory.
    #[test]
    fn five_unreadable_fields() {
        // The next directory where the seventh field is, after `bad`, five times.
        let entries = |bad: (u16, u16, u32, u32)| [&[(0x100, 4, 1, 1)][..], &[bad; 5], &[(98, 0, 0, 0)]].concat();
        let circle = |bad| [one(&entries(bad), 0), directory(&[(0x100, 4, 1, 1)], 98)].concat();
        assert_eq!(circle((0x9999, 7, 5, MANY)).len(), 98 + 18);
        assert!(!sane(&circle((0x9999, 7, 5, MANY))));
        assert!(sane(&circle((0x9999, 7, 5, 4096))));
        // Four are passed over.
        let four = [&[(0x9999, 7, 5, MANY); 4][..], &[(0x100, 4, 1, 1), (98, 0, 0, 0)]].concat();
        assert!(sane(&[one(&four, 0), directory(&[(0x100, 4, 1, 1)], 98)].concat()));
        // In a RAF the places count from its TIFF: past 4 GB from the start of the file, the same.
        let huge = [one(&entries((0x9999, 7, 5, MANY - 50)), 0), directory(&[(0x9999, 5, MANY, 0)], 0)].concat();
        let raf = [&b"FUJIFILM"[..], &[0; 92], &104u32.to_be_bytes(), &huge].concat();
        assert!(!sane(&raf) && sane(&huge));
    }

    /// The blocks of a Minolta MRW: one whose length goes round to nothing, which rawler reads for
    /// ever, one past the end, and the directory in the block TTW.
    #[test]
    fn mrw_blocks() {
        let refused = |file: &[u8]| !sane(file) && crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(file)).is_err();
        let block = |name: &[u8], data: &[u8]| [name, &(data.len() as u32).to_be_bytes(), data].concat();
        let file = |blocks: &[u8]| [&b"\0MRM"[..], &(blocks.len() as u32).to_be_bytes(), blocks].concat();
        let round = [&b"\0MRM\0\0\0\x40\0PAD\xFF\xFF\xFF\xF8"[..], &[0; 64]].concat();
        assert!(refused(&round) && refused(&round[..16]));
        let ttw = |count: u32| [&b"MM\0*\0\0\0\x08\0\x01\x99\x99\0\x07"[..], &count.to_be_bytes(), &[0; 12]].concat();
        let good = file(&[block(b"\0PRD", &[0; 24]), block(b"\0TTW", &ttw(1))].concat());
        assert!(sane(&good));
        assert!(refused(&file(&[block(b"\0PRD", &[0; 24]), block(b"\0TTW", &ttw(MANY))].concat())));
    }

    /// The heaps of a Canon CRW: one that holds itself, read 30 to the 9th times, and
    /// records that each copy the same bytes, 300 MB from a file of 1 MB.
    #[test]
    fn crw_heaps() {
        use crate::raw_meta::tests::{ciff, heap};
        let itself = |n: usize| ciff(&heap(&[], &vec![(0x300a, 2 + 10 * n as u32 + 4, 0); n]));
        assert!(!sane(&itself(30)));
        let decoder = crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(&itself(6)));
        assert!(decoder.is_err());
        let shared = |n: u16| ciff(&heap(&vec![0; 1 << 20], &(0..n).map(|i| (0x0800 + i, 1 << 20, 0)).collect::<Vec<_>>()));
        assert!(!sane(&shared(300)) && sane(&shared(3)));
        // Data past the end, where rawler stops with a panic; a record it does not know.
        assert!(!sane(&ciff(&heap(&[], &[(0x0801, 100, 0)]))));
        assert!(sane(&ciff(&heap(&[], &[(0x8801, 100, 0)]))));
        let props = heap(&[0; 28], &[(0x1810, 28, 0), (0x5803, 1, 1)]);
        assert!(sane(&ciff(&heap(&props, &[(0x300a, props.len() as u32, 0)]))));
    }
}
