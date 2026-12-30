//! What a RAW file declares in the parts rawler 0.8.0 reads to open it, checked before it does:
//! rawler sets aside the memory of a field for the count written there (32 bits, up to 32 GB)
//! before it looks whether the file has the bytes, and follows for ever a length or a directory
//! that takes it back to where it was. Read here as rawler reads them: the directories of a TIFF and
//! those right below them (and the two TIFF parts of a RAF), the maker notes and the directories it
//! reads for one maker only, the boxes of a CR3 with their tables and TIFF parts and those in its
//! CTMD sample, the blocks of an MRW, the heaps of a CRW.
//! Not read here: an ICC profile, which rawler takes for a directory too: a good one would declare
//! nonsense.

use rawler::formats::bmff::{FileBox, ext_cr3::cr3desc::Cr3DescBox};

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
        raf(bytes, &mut left)
    } else if bytes.get(6..14) == Some(b"HEAPCCDR") {
        heap(bytes, u32_at(bytes, 2, true).unwrap_or(0) as usize, bytes.len(), 1, &mut left)
    } else {
        boxes(bytes, 0, bytes.len(), 0, &mut left)
            .and_then(|()| ctmd(bytes, &mut left))
            .and_then(|()| tiff(bytes, 0, &mut left))
            .and_then(|found| found.map_or(Ok(()), |found| found.of_the_maker(&mut left)))
    };
    read.is_ok()
}

/// The two TIFF parts of a Fujifilm RAF, and the maker note, in one or the other for rawler.
fn raf(bytes: &[u8], left: &mut Left) -> Result<(), TooMuch> {
    let mut parts = Vec::new();
    // Where the EXIF (in a JPEG, after 12 bytes) and the directory of the sensor are.
    for (at, more) in [(84, 12), (100, 0)] {
        let base = u64::from(u32_at(bytes, at, false).unwrap_or(0)) + more;
        parts.extend(tiff(bytes.get(base as usize..).unwrap_or(&[]), base, left)?);
    }
    if !parts.iter().any(Found::known) {
        return Ok(());
    }
    parts.iter().flat_map(|part| part.notes.iter().map(|note| (part.tiff, note))).try_for_each(|(tiff, note)| tiff.maker_note(note, false, left))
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
    Tiff { bytes: bytes.get(tiff..).unwrap_or(&[]), little: false, base: 0, corr: 0 }.alone(8, left)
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

/// A field: its type, its data, and where they are in the TIFF.
type Field<'a> = (u16, &'a [u8], usize);

/// What the directories of a TIFF hold that rawler reads afterwards, by the maker of the camera.
struct Found<'a> {
    tiff: Tiff<'a>,
    /// The makers and the models it says: of a good file one.
    makers: Vec<&'a [u8]>,
    models: Vec<&'a [u8]>,
    notes: Vec<Field<'a>>,
    /// Sony's own directory, Kodak's, Panasonic's of the camera.
    sony: Vec<Field<'a>>,
    kodak: Vec<Field<'a>>,
    panasonic: Vec<Field<'a>>,
    dng: bool,
    strips: bool,
}

/// The directories of a TIFF that starts at `base` in its file, one after the other, and those
/// right below them. `None` if it is not one.
fn tiff<'a>(bytes: &'a [u8], base: u64, left: &mut Left) -> Result<Option<Found<'a>>, TooMuch> {
    chain(bytes, base, usize::MAX, left)
}

/// `tiff`, but of the directories one after the other the first `most`.
fn chain<'a>(bytes: &'a [u8], base: u64, most: usize, left: &mut Left) -> Result<Option<Found<'a>>, TooMuch> {
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Ok(None),
    };
    // TIFF, Panasonic, Olympus, OM System.
    if !matches!(u16_at(bytes, 2, little), Some(42 | 85 | 21330 | 20306)) {
        return Ok(None);
    }
    let tiff = Tiff { bytes, little, base, corr: 0 };
    let (mut makers, mut models, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let (mut sony, mut kodak, mut panasonic) = (Vec::new(), Vec::new(), Vec::new());
    let (mut dng, mut strips) = (false, false);
    let mut anywhere = |tag, field| match tag {
        0x927C => notes.push(field),
        0x111 => strips = true,
        _ => {}
    };
    let mut next = u32_at(bytes, 4, little).unwrap_or(0);
    for _ in 0..most {
        if next == 0 {
            break;
        }
        let mut below = Vec::new();
        next = tiff.directory(next, left, |tag, kind, data, at| {
            let field = (kind, data, at);
            match tag {
                0x10F => makers.push(data),
                0x110 => models.push(data),
                0x120 => panasonic.push(field),
                0xC612 => dng = true,
                0xC634 => sony.push(field),
                33424 => kodak.push(field),
                _ => {}
            }
            // SubIFDs, Exif, GPS, Kodak's, Fujifilm's.
            if matches!(tag, 0x14A | 0x8769 | 0x8825 | 33424 | 0xF000) {
                below.extend(places(field, little));
            }
            anywhere(tag, field);
        })?;
        for at in below {
            tiff.directory(at, left, |tag, kind, data, at| anywhere(tag, (kind, data, at)))?;
        }
    }
    Ok(Some(Found { tiff, makers, models, notes, sony, kodak, panasonic, dng, strips }))
}

/// Where rawler looks for the directories below that a field points at.
fn places((kind, data, at): Field, little: bool) -> Vec<u32> {
    match kind {
        4 => (0..data.len() / 4).filter_map(|i| u32_at(data, i * 4, little)).collect(),
        7 => vec![at as u32],
        // A type rawler does not know: the first byte (13 is one, where it is wrong).
        0 | 13.. => data.first().map(|b| u32::from(*b)).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The first number of a field, as rawler takes one: 0 where there is none or it is not of numbers.
/// Refused in a type no camera writes a place in, which rawler would turn into one.
fn number((kind, data, _): Field, little: bool) -> Result<u32, TooMuch> {
    match kind {
        1 => Ok(data.first().map_or(0, |b| u32::from(*b))),
        3 => Ok(u16_at(data, 0, little).map_or(0, u32::from)),
        4 => Ok(u32_at(data, 0, little).unwrap_or(0)),
        0 | 2 | 7 | 13.. => Ok(0),
        _ => Err(TooMuch),
    }
}

impl Found<'_> {
    /// Is the camera one rawler has? It gives any other back before it reads what is the maker's, and
    /// ImageMagick may develop it.
    fn known(&self) -> bool {
        let said = |fields: &[&[u8]]| -> std::collections::HashSet<String> {
            let texts = fields.iter().map(|data| data.split(|b| *b == 0).next().unwrap_or(data));
            texts.filter_map(|text| std::str::from_utf8(text).ok()).map(|text| text.trim_end().to_string()).collect()
        };
        let (makers, models) = (said(&self.makers), said(&self.models));
        rawler::global_loader().get_cameras().keys().any(|(maker, model, _)| makers.contains(maker) && models.contains(model))
    }

    /// What rawler reads once it knows the maker, for each one the file says. Not in a DNG, whoever
    /// made it.
    fn of_the_maker(&self, left: &mut Left) -> Result<(), TooMuch> {
        let Tiff { bytes, little, .. } = self.tiff;
        let by = |names: &[&str]| !self.dng && self.makers.iter().any(|m| names.iter().any(|name| m.starts_with(name.as_bytes())));
        if by(&["Phase One", "Leaf"]) {
            phase_one_note(bytes, left)?;
        }
        // rawler reads a DCS560C as a Canon, and the note of these before it looks for the camera.
        if by(&["Canon"]) || (!self.dng && self.models.iter().any(|m| m.starts_with(b"DCS560C"))) {
            self.notes.iter().try_for_each(|note| self.tiff.alone(note.2, left))?;
        }
        if !self.known() {
            return Ok(());
        }
        if by(&["OLYMPUS", "OM Digital Solutions"]) {
            self.notes.iter().try_for_each(|note| self.tiff.olympus_note(note, left))?;
        }
        if by(&["SAMSUNG"]) {
            self.notes.iter().try_for_each(|note| self.tiff.maker_note(note, true, left))?;
        }
        if by(&["SONY", "Nikon", "NIKON CORPORATION", "PENTAX", "RICOH IMAGING", "SEIKO EPSON", "EASTMAN KODAK", "Eastman Kodak"]) {
            self.notes.iter().try_for_each(|note| self.tiff.maker_note(note, false, left))?;
        }
        // Without strips it is a DSLR-A100, which has something else there.
        if by(&["SONY"]) && self.strips {
            self.sony.iter().try_for_each(|(_, data, _)| sony(bytes, u32_at(data, 0, true).unwrap_or(0), left))?;
        }
        if by(&["Kodak"]) {
            self.kodak.iter().try_for_each(|field| self.tiff.alone(number(*field, little)? as usize, left))?;
        }
        if by(&["Panasonic", "LEICA"]) {
            self.panasonic.iter().try_for_each(|(_, data, _)| tiff(data, 0, left).map(|_| ()))?;
        }
        Ok(())
    }
}

/// A TIFF, from its first byte, which is at `base` in the file. Its fields say where their data are
/// from `corr` bytes further on.
#[derive(Clone, Copy)]
struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
    base: u64,
    corr: u32,
}

impl<'a> Tiff<'a> {
    /// A directory: `field` gets the tag, type, data and place of each entry whose data the file
    /// has. Where the next directory is, read where rawler's reader is left: after the last entry,
    /// or after the fifth in a row it could not read; 0 if that one's data are past the end, as the
    /// reader is then there.
    fn directory(&self, at: u32, left: &mut Left, mut field: impl FnMut(u16, u16, &'a [u8], usize)) -> Result<u32, TooMuch> {
        /// The last place rawler can go to: its places are of 32 bits, from the start of the file.
        const LAST: u64 = u32::MAX as u64;
        let &Tiff { bytes, little, base, corr } = self;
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
            let data_at = if size <= 4 { entry + 8 } else { u32_at(bytes, entry + 8, little).map_or(u32::MAX, |at| at.wrapping_add(corr)) as usize };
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

    /// A directory, and none after it nor below.
    fn alone(&self, at: usize, left: &mut Left) -> Result<(), TooMuch> {
        self.directory(at as u32, left, |_, _, _, _| {}).map(|_| ())
    }

    /// The directory of a maker note, after the name some makers put first (rawler's
    /// `parse_makernote`). `relative`: its places count from the directory.
    fn maker_note(&self, &(kind, data, at): &Field, relative: bool, left: &mut Left) -> Result<(), TooMuch> {
        if kind != 7 {
            return Ok(());
        }
        let marked = |at: usize, mark: &[u8]| data.get(at..at + 2) == Some(mark);
        if data.starts_with(b"PENTAX") {
            return Tiff { little: marked(8, b"II"), corr: at as u32, ..*self }.alone(at + 10, left);
        }
        if data.starts_with(b"Nikon\0\x02") {
            let bytes = self.bytes.get(at + 10..).unwrap_or(&[]);
            return Tiff { bytes, little: marked(10, b"II"), base: self.base + at as u64 + 10, corr: 0 }.alone(8, left);
        }
        const NAMES: [(&[u8], usize); 6] = [(b"OLYMPUS", 12), (b"OLYMP", 8), (b"EPSON", 8), (b"FUJIFILM", 12), (b"SONY DSC ", 12), (b"AOC\0", 4)];
        let mut start = NAMES.iter().find(|(name, _)| data.starts_with(name)).map_or(0, |(_, len)| *len);
        let mut little = self.little;
        for (mark, order) in [(b"II", true), (b"MM", false)] {
            if marked(start, mark) {
                (start, little) = (start + 2, order);
            }
        }
        Tiff { little, corr: if relative { (at + start) as u32 } else { 0 }, ..*self }.alone(at + start, left)
    }

    /// The maker note of an Olympus or OM System, and the directories below it: of the lens and
    /// flash, of the picture's development (their places from the start of the note), and an old one
    /// of the sensor.
    fn olympus_note(&self, &(kind, data, at): &Field, left: &mut Left) -> Result<(), TooMuch> {
        if kind != 7 {
            return Ok(());
        }
        const NAMES: [(&[u8], usize); 3] = [(b"OLYMPUS", 12), (b"OLYMP", 8), (b"OM SYSTEM", 16)];
        let start = NAMES.iter().find(|(name, _)| data.starts_with(name)).map_or(0, |(_, len)| *len);
        let (mut inside, mut sensor) = (Vec::new(), Vec::new());
        self.directory((at + start) as u32, left, |tag, kind, data, place| {
            // Whatever the type and the count, rawler takes the 4 bytes that are there.
            let four = u32_at(self.bytes, place, self.little);
            match tag {
                0x2010 => inside.extend(four),
                0x2040 if start >= 12 => inside.extend(four.filter(|at| *at != 0)),
                0x3000 => sensor.extend(places((kind, data, place), self.little)),
                _ => {}
            }
        })?;
        let note = Tiff { bytes: self.bytes.get(at..).unwrap_or(&[]), base: self.base + at as u64, ..*self };
        inside.into_iter().try_for_each(|at| note.alone(at as usize, left))?;
        sensor.into_iter().try_for_each(|at| self.alone(at as usize, left))
    }
}

/// Sony's own directory at `at`, and the one it says where to find, in code.
fn sony(bytes: &[u8], at: u32, left: &mut Left) -> Result<(), TooMuch> {
    let (mut start, mut length, mut key) = (Ok(0), Ok(0), 0);
    Tiff { bytes, little: true, base: 0, corr: 0 }.directory(at, left, |tag, kind, data, at| match tag {
        0x7200 => start = number((kind, data, at), true),
        0x7201 => length = number((kind, data, at), true),
        0x7221 => key = u32_at(data, 0, true).unwrap_or(0),
        _ => {}
    })?;
    let (start, length) = (start?, length? / 4 * 4);
    // Past the end of the file rawler does not read it.
    let Some(coded) = bytes.get(start as usize..).and_then(|b| b.get(..length as usize)) else { return Ok(()) };
    left.take(length.into())?;
    // Its places count from the start of the file.
    Tiff { bytes: &sony_decoded(coded, key), little: true, base: 0, corr: start.wrapping_neg() }.alone(0, left)
}

/// The bytes Sony keeps in code, with their key (the method of dcraw, as rawler has it).
fn sony_decoded(coded: &[u8], key: u32) -> Vec<u8> {
    let (mut pad, mut last) = ([0u32; 128], key);
    for p in &mut pad[..4] {
        last = last.wrapping_mul(48_828_125).wrapping_add(1);
        *p = last;
    }
    pad[3] = pad[3] << 1 | (pad[0] ^ pad[2]) >> 31;
    for p in 4..127 {
        pad[p] = (pad[p - 4] ^ pad[p - 2]) << 1 | (pad[p - 3] ^ pad[p - 1]) >> 31;
    }
    pad.iter_mut().for_each(|p| *p = p.swap_bytes());
    let words = coded.as_chunks::<4>().0.iter().enumerate();
    let decoded = words.flat_map(|(i, word)| {
        let p = (i + 127) % 128;
        pad[p] = pad[(p + 1) % 128] ^ pad[(p + 65) % 128];
        (u32::from_le_bytes(*word) ^ pad[p]).to_le_bytes()
    });
    decoded.collect()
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

/// The TIFF parts in the first sample of a CR3's CTMD track, which rawler reads for the metadata
/// and the colours: records, and in some of them blocks. After `boxes`, which looks at what rawler
/// asks for to find it.
fn ctmd(bytes: &[u8], left: &mut Left) -> Result<(), TooMuch> {
    let first = || {
        let file = FileBox::parse(std::io::Cursor::new(bytes)).ok()?;
        file.moov.traks.iter().map(|t| &t.mdia.minf.stbl).find(|s| s.stsd.ctmd.is_some())?.get_sample_offset(1)
    };
    // Where rawler panics here, it does so when it is given the file, or before it reads the sample.
    let Some((at, size)) = std::panic::catch_unwind(first).ok().flatten() else { return Ok(()) };
    let mut records = bytes.get(at..).and_then(|b| b.get(..size)).unwrap_or(&[]);
    while let Some((kind, record, rest)) = part(records, 12) {
        left.take(record.len() as u64)?;
        let mut blocks = if (7..=9).contains(&kind) { record } else { &[] };
        while let Some((tag, block, rest)) = part(blocks, 8) {
            if tag == 0x927C || (kind, tag) == (7, 0x8769) {
                left.take(block.len() as u64)?;
                // The first directory alone: Canon has something else where the next one would be.
                chain(block, 0, 1, left)?;
            }
            blocks = rest;
        }
        records = rest;
    }
    Ok(())
}

/// The first record or block of a CTMD sample: its kind, its data after a head of `head` bytes
/// (the length of it all, the kind), and the bytes after it.
fn part(bytes: &[u8], head: usize) -> Option<(u16, &[u8], &[u8])> {
    let (whole, rest) = bytes.split_at_checked(u32_at(bytes, 0, true)? as usize)?;
    Some((u16_at(bytes, 4, true)?, whole.get(head..)?, rest))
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

    /// The directories in the first sample of a CR3's CTMD track, made up here with the few boxes
    /// rawler wants: a field that says 32 GB in each of the four rawler reads, and in those below
    /// them. Not the ones it leaves alone: other records and blocks, and a next directory, which in
    /// Canon's own are four bytes of something else.
    #[test]
    fn cr3_samples() {
        let huge = one(&[(0x9999, 5, MANY, 0)], 0);
        let numbers = |numbers: &[u32]| numbers.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
        // The sample at `at`, 0 for where it is.
        let file = |sample: &[u8], at: u32| {
            let boxes = |at: u32| {
                let stsd = boxed(b"stsd", &[&[0; 8][..], &boxed(b"CTMD", &[0; 12])].concat());
                let tables = [(b"stts", &[0, 0][..]), (b"stsc", &[0, 1, 1, 1, 1]), (b"stsz", &[0, 0, 1, sample.len() as u32]), (b"co64", &[0, 1, 0, at])];
                let tables: Vec<u8> = tables.iter().flat_map(|(name, said)| boxed(*name, &numbers(said))).collect();
                let minf = boxed(b"minf", &[boxed(b"dinf", &[]), boxed(b"stbl", &[stsd, tables].concat())].concat());
                let mdia = boxed(b"mdia", &[boxed(b"mdhd", &[0; 24]), boxed(b"hdlr", &[0; 4]), minf].concat());
                let trak = boxed(b"trak", &[boxed(b"tkhd", &[0; 4]), mdia].concat());
                [boxed(b"ftyp", b"crx \0\0\0\x01crx "), boxed(b"moov", &[boxed(b"mvhd", &[0; 20]), trak].concat())].concat()
            };
            let at = if at == 0 { boxes(0).len() as u32 + 8 } else { at };
            [boxes(at), boxed(b"mdat", sample)].concat()
        };
        let block = |tag: u16, data: &[u8]| [&(data.len() as u32 + 8).to_le_bytes()[..], &tag.to_le_bytes(), &[0; 2], data].concat();
        let record = |kind: u16, data: &[u8]| [&(data.len() as u32 + 12).to_le_bytes()[..], &kind.to_le_bytes(), &[0; 6], data].concat();
        let said = |kind, tag, tiff: &[u8]| sane(&file(&[record(1, &[0; 12]), record(kind, &[block(0x1234, &[0; 5]), block(tag, tiff)].concat())].concat(), 0));
        // rawler finds the sample where this says it is.
        let good = file(&record(8, &block(0x927C, &one(&[(0x100, 4, 1, 1)], 0))), 0);
        let there = rawler::formats::bmff::FileBox::parse(std::io::Cursor::new(&good)).unwrap().moov.traks[0].mdia.minf.stbl.get_sample_offset(1);
        assert!(there.is_some_and(|(at, size)| at + size == good.len()) && sane(&good));
        for (kind, tag) in [(7, 0x8769), (7, 0x927C), (8, 0x927C), (9, 0x927C)] {
            assert!(!said(kind, tag, &huge), "{kind} {tag:#x}");
            let below = [one(&[(0x8769, 4, 1, 26)], 0), directory(&[(0x9999, 5, MANY, 0)], 0)].concat();
            assert!(!said(kind, tag, &below), "{kind} {tag:#x}");
            let next = [one(&[(0x100, 4, 1, 1)], 26), directory(&[(0x9999, 5, MANY, 0)], 0)].concat();
            assert!(said(kind, tag, &next), "{kind} {tag:#x}");
        }
        assert!(said(8, 0x8769, &huge) && said(10, 0x927C, &huge) && said(7, 0x1234, &huge));
        // Records and blocks that end past the sample, or say they are shorter than their own head,
        // and a sample past the end of the file, or in no chunk: left to rawler.
        let bad = record(8, &block(0x927C, &huge));
        let odd = |at: usize, size: u32| sane(&file(&[&bad[..at], &size.to_le_bytes(), &bad[at + 4..]].concat(), 0));
        for size in [0, 7, 1000] {
            assert!(odd(0, size) && odd(12, size), "{size}");
        }
        assert!(sane(&file(&bad, MANY)) && !sane(&file(&bad, 0)));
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

    /// The last field of a directory of a RAF at a place past 4 GB from the start of the file: rawler
    /// does not go there, and reads where the next directory is.
    #[test]
    fn last_field_past_4_gb() {
        let raf = |many| {
            let parts = [one(&[(0x9999, 7, 5, MANY - 50)], 26), directory(&[(0x9999, 5, many, 0)], 0)].concat();
            [&b"FUJIFILM"[..], &[0; 92], &104u32.to_be_bytes(), &parts].concat()
        };
        assert!(!sane(&raf(MANY)) && sane(&raf(1)));
    }

    /// A TIFF whose main directory says `make` and `model` and has `more`, with an EXIF directory
    /// whose maker note is `note`, at 200 (both texts longer than 4 bytes: shorter ones are in the entry).
    fn noted((make, model): (&str, &str), more: &[(u16, u16, u32, u32)], note: &[u8]) -> Vec<u8> {
        let said = [(0x10F, 2, make.len() as u32 + 1, 80), (0x110, 2, model.len() as u32 + 1, 110), (0x8769, 4, 1, 160)];
        let mut out = one(&[&said, more].concat(), 0);
        for (at, text) in [(80, make), (110, model)] {
            out.resize(at, 0);
            out.extend(text.as_bytes());
        }
        out.resize(160, 0);
        out.extend(directory(&[(0x927C, 7, note.len() as u32, 200)], 0));
        out.resize(200, 0);
        out.extend(note);
        out
    }

    /// A directory of one field of `count` made-up items.
    fn field(count: u32) -> Vec<u8> {
        directory(&[(0x9999, 5, count, 0)], 0)
    }

    /// The maker notes, after the name each maker puts first, and the directories below that of an
    /// Olympus: all made up. rawler reads that of a Canon before it looks for the camera.
    #[test]
    fn maker_notes() {
        let big_endian = |count: u32| [&[0, 1, 0x99, 0x99, 0, 5][..], &count.to_be_bytes(), &[0; 8]].concat();
        let after = |name: &'static [u8]| move |count: u32| [name, &field(count)].concat();
        let below = |tag: u16, kind: u16| {
            move |count: u32| {
                // From the start of the note, or of the file.
                let at = if tag == 0x3000 { 230 } else { 30 };
                [b"OLYMPUS\0II\x03\0", &directory(&[(tag, kind, 1, at)], 0)[..], &field(count)].concat()
            }
        };
        // The camera, and its note with a field of that many items.
        type Note = (&'static str, &'static str, Box<dyn Fn(u32) -> Vec<u8>>);
        let notes: Vec<Note> = vec![
            ("Canon", "", Box::new(field)),
            ("SONY", "DSLR-A300", Box::new(field)),
            ("SONY", "DSLR-A300", Box::new(after(b"SONY DSC \0\0\0"))),
            ("NIKON CORPORATION", "NIKON 1 J5", Box::new(|count| [b"Nikon\0\x02\x10\0\0", &one(&[(0x9999, 5, count, 0)], 0)[..]].concat())),
            ("PENTAX Corporation", "PENTAX K10D", Box::new(after(b"AOC\0II"))),
            ("PENTAX Corporation", "PENTAX K10D", Box::new(move |count| [b"AOC\0MM", &big_endian(count)[..]].concat())),
            ("RICOH IMAGING COMPANY, LTD.", "PENTAX K-1 Mark II", Box::new(after(b"PENTAX \0II"))),
            ("SAMSUNG", "NX1000", Box::new(field)),
            ("SEIKO EPSON CORP.", "R-D1", Box::new(after(b"EPSON\0\x01\0"))),
            ("EASTMAN KODAK COMPANY", "KODAK EasyShare Z990 Digital Camera", Box::new(field)),
            ("OLYMPUS IMAGING CORP.", "C7070WZ", Box::new(after(b"OLYMP\0\x01\0"))),
            ("OLYMPUS CORPORATION", "E-PL8", Box::new(after(b"OLYMPUS\0II\x03\0"))),
            ("OM Digital Solutions", "OM-3", Box::new(after(b"OM SYSTEM\0\0\0II\x04\0"))),
            ("OLYMPUS CORPORATION", "E-PL8", Box::new(below(0x2010, 13))),
            ("OLYMPUS CORPORATION", "E-PL8", Box::new(below(0x2040, 4))),
            ("OLYMPUS CORPORATION", "E-PL8", Box::new(below(0x3000, 4))),
        ];
        for (n, (make, model, note)) in notes.iter().enumerate() {
            let camera = (*make, *model);
            assert!(sane(&noted(camera, &[], &note(1))), "{n}: {make}");
            assert!(!sane(&noted(camera, &[], &note(MANY))), "{n}: {make}");
            // The same in a DNG, where rawler does not read it, or of a camera it does not have.
            assert!(sane(&noted(camera, &[(0xC612, 1, 4, 1)], &note(MANY))), "{n}: {make}, a DNG");
            assert_eq!(sane(&noted((make, "Not a real camera"), &[], &note(MANY))), *make != "Canon", "{n}: {make}, another");
        }
        assert!(sane(&noted(("Not a real maker", "NX1000"), &[], &field(MANY))));
        // 320 MB, that a computer has if they are asked for.
        let canon = noted(("Canon", ""), &[], &field(40 << 20));
        let (opened, most) = crate::test_alloc::peak(|| crate::raw_meta::raw_decoder(&rawler::rawsource::RawSource::new_from_slice(&canon)).is_ok());
        assert!(!opened && most < 64 << 20, "{most} bytes held");
        // The EXIF of a RAF, whose places count from its own start.
        let raf = |count| [&b"FUJIFILM"[..], &[0; 76], &92u32.to_be_bytes(), &[0; 16], &noted(("FUJIFILM", "FinePix E550"), &[], &[b"FUJIFILM\x0C\0\0\0", &field(count)[..]].concat())].concat();
        assert!(sane(&raf(1)) && !sane(&raf(MANY)));
    }

    /// The directories rawler reads for one maker only: Sony's own, with the one it keeps in code (by
    /// the key 0x01020304 here, made with the method of dcraw apart from this program), Kodak's at a
    /// place in 16 bits, Panasonic's of the camera.
    #[test]
    fn directories_of_one_maker() {
        let strips = (0x111, 4, 1, 1);
        let sony = |inside: &[u8]| noted(("SONY", "DSLR-A300"), &[strips, (0xC634, 1, 4, 200)], inside);
        assert!(sane(&sony(&field(1))) && !sane(&sony(&field(MANY))));
        // Without strips it is not a directory (DSLR-A100).
        assert!(sane(&noted(("SONY", "DSLR-A300"), &[(0xC634, 1, 4, 200)], &[&[0; 12][..], &field(MANY)].concat())));
        let coded = |kind: u16, bytes: &[u8]| {
            // At 242, after the directory of 42 bytes at 200.
            sony(&[&directory(&[(0x7200, kind, 1, 242), (0x7201, 4, 1, bytes.len() as u32), (0x7221, 7, 4, 0x0102_0304)], 0), bytes].concat())
        };
        let good = [119, 102, 225, 207, 229, 34, 39, 79, 141, 234, 18, 237, 190, 199, 237, 113, 247, 24, 213, 118];
        let mut bad = good;
        bad[6..10].copy_from_slice(&[217, 176, 114, 21]);
        assert!(sane(&coded(4, &good)) && !sane(&coded(4, &bad)));
        // A place as a number with a sign, which no camera writes there.
        assert!(!sane(&coded(9, &bad)));
        let kodak = |count| noted(("Kodak", "DCS Pro 14N"), &[(0x8290, 3, 1, 200)], &field(count));
        assert!(sane(&kodak(1)) && !sane(&kodak(MANY)));
        let panasonic = |count| noted(("Panasonic", "DMC-L10"), &[(0x120, 7, 26, 200)], &one(&[(0x9999, 5, count, 0)], 0));
        assert!(sane(&panasonic(1)) && !sane(&panasonic(MANY)));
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
