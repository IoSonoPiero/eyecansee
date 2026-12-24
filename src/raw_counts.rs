//! What a RAW file declares in the directories rawler 0.8.0 reads to open it, checked before it
//! does: rawler sets aside the memory of a field for the count written there (32 bits, up to 32 GB)
//! before it looks whether the file has the bytes. Read here: the directories of a TIFF and those
//! right below them (and the two TIFF parts of a RAF), the maker note of a Phase One or Leaf, the
//! tables and the TIFF parts of a CR3. Not read here: the other maker notes, and an ICC profile,
//! which rawler takes for a directory too: a good one would declare nonsense.

use rawler::formats::bmff::ext_cr3::cr3desc::Cr3DescBox;

use crate::binary::{u16_at, u32_at};

/// What a file may ask for however short it is: a file can be given here cut, its first part alone.
const LEAST: u64 = 256 << 20;
/// What a directory, an entry or a box takes besides its data, about: it also ends the directories
/// that go round in a circle, which rawler would follow for ever.
const EACH: u64 = 128;

/// The file asks for more than `sane` allows.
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
    let read = if bytes.starts_with(b"FUJIFILM") {
        // Where the EXIF (in a JPEG, after 12 bytes) and the directory of the sensor are.
        let part = |at, more| bytes.get((u32_at(bytes, at, false)? as usize).checked_add(more)?..);
        [part(84, 12), part(100, 0)].into_iter().flatten().try_for_each(|part| tiff(part, &mut left).map(|_| ()))
    } else {
        boxes(bytes, 0, bytes.len(), 0, &mut left)
            .and_then(|()| tiff(bytes, &mut left))
            .and_then(|phase_one| if phase_one { phase_one_note(bytes, &mut left) } else { Ok(()) })
    };
    read.is_ok()
}

/// The directories of a TIFF, one after the other: is it of a Phase One or a Leaf?
fn tiff(bytes: &[u8], left: &mut Left) -> Result<bool, TooMuch> {
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Ok(false),
    };
    // TIFF, Panasonic, Olympus, OM System.
    if !matches!(u16_at(bytes, 2, little), Some(42 | 85 | 21330 | 20306)) {
        return Ok(false);
    }
    let mut phase_one = false;
    let mut next = u32_at(bytes, 4, little).unwrap_or(0);
    while next != 0 {
        let mut below = Vec::new();
        next = directory(bytes, next as usize, little, left, |tag, kind, data, at| match tag {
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
            directory(bytes, at as usize, little, left, |_, _, _, _| {})?;
        }
    }
    Ok(phase_one)
}

/// A directory: `field` gets the tag, type, data and place of each entry whose data the file has.
/// Where the next directory is; 0 if there is none, and if the last entry cannot be read, as
/// rawler's reader is then past the end.
fn directory(bytes: &[u8], at: usize, little: bool, left: &mut Left, mut field: impl FnMut(u16, u16, &[u8], usize)) -> Result<u32, TooMuch> {
    left.take(EACH)?;
    // rawler reads no more entries than these.
    let count = usize::from(u16_at(bytes, at, little).unwrap_or(0)).min(4096);
    let mut entry = at + 2;
    let mut read = true;
    for _ in 0..count {
        let (Some(tag), Some(kind), Some(items)) = (u16_at(bytes, entry, little), u16_at(bytes, entry + 2, little), u32_at(bytes, entry + 4, little)) else { return Ok(0) };
        let size = u64::from(items) * [1, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8].get(usize::from(kind)).unwrap_or(&1);
        left.take(size)?;
        let data_at = if size <= 4 { entry + 8 } else { u32_at(bytes, entry + 8, little).unwrap_or(u32::MAX) as usize };
        let data = bytes.get(data_at..).and_then(|b| b.get(..usize::try_from(size).ok()?));
        if let Some(data) = data {
            field(tag, kind, data, data_at);
        }
        read = data.is_some() || data_at == u32::MAX as usize;
        entry += 12;
    }
    Ok(if read { u32_at(bytes, entry, little).unwrap_or(0) } else { 0 })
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
    /// The boxes that hold others, each in the one before.
    const PATH: [&[u8]; 6] = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"];
    while at < end {
        left.take(EACH)?;
        let (Some(size), Some(name)) = (u32_at(bytes, at, false), bytes.get(at + 4..at + 8)) else { return Ok(()) };
        let (mut data, mut size) = (at + 8, u64::from(size));
        if size == 1 {
            let Some(long) = bytes.get(data..data + 8).and_then(|b| b.try_into().ok()) else { return Ok(()) };
            (data, size) = (data + 8, u64::from_be_bytes(long));
        }
        let Some(stop) = usize::try_from(size).ok().and_then(|s| at.checked_add(s)) else { return Ok(()) };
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
                tiff(bytes.get(data..stop).unwrap_or(&[]), left)?;
            }
            b"uuid" if depth == 1 && bytes.get(data..data + 16) == Some(&Cr3DescBox::UUID) => boxes(bytes, data + 16, stop, PATH.len(), left)?,
            _ if PATH.get(depth) == Some(&name) => boxes(bytes, data + if name == b"stsd" { 8 } else { 0 }, stop, depth + 1, left)?,
            _ => {}
        }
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
}
