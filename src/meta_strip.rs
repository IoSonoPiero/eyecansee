//! What a saved file keeps of the original's metadata, when the user chooses it while saving
//! (#55): everything (the rule of every save), everything but the place, or nothing but what the
//! picture needs to look right (its colour profile; the pixels are already upright). Without the
//! place: the GPS directory of the EXIF, the GPS and place properties of the XMP and the place
//! fields of the IPTC, as Lightroom's "Remove Location Info" with its saved locations.

use std::ops::Range;

/// What a new file keeps of the original's metadata.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Keep {
    #[default]
    All,
    /// Everything but where the photo was taken.
    NoPlace,
    /// Only the colour profile.
    Nothing,
}

impl Keep {
    pub const ALL: [Keep; 3] = [Keep::All, Keep::NoPlace, Keep::Nothing];

    /// The Fluent id of its name in the menus.
    pub fn label(self) -> &'static str {
        match self {
            Keep::All => "meta-keep-all",
            Keep::NoPlace => "meta-keep-no-place",
            Keep::Nothing => "meta-keep-nothing",
        }
    }
}

/// The yellow line when saving an image with a cover box (#359): the box hides pixels, and with
/// everything kept the file still records where the photo was taken. `place` (whether the photo
/// records it) is asked last: it reads the metadata again.
pub fn warn_place(cover: bool, keep: Keep, place: impl FnOnce() -> bool) -> bool {
    cover && keep == Keep::All && place()
}

/// The EXIF (a TIFF structure) holds a position: a latitude in its GPS directory. Some cameras
/// write the directory with its version only, which says nowhere. Read leniently, as the panel
/// reads it (`meta::lenient`, issue #68): a part kamadak-exif rejects does not hide the place.
pub fn exif_has_position(t: &[u8]) -> bool {
    crate::meta::lenient(|r| r.read_raw(t.to_vec())).is_some_and(|e| e.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY).is_some())
}

/// IPTC-IIM datasets of the place: content location code and name (2:26, 2:27), city (2:90),
/// sublocation (2:92), province or state (2:95), country code and name (2:100, 2:101).
const IIM_PLACE: [u8; 7] = [26, 27, 90, 92, 95, 100, 101];

/// The fields of a TIFF's first directory that hold whole metadata, which can say the place: XMP, IPTC
/// and the Photoshop block. A program that copies the metadata of a TIFF leaves them in the EXIF of a
/// JPEG, PNG or WebP too, where the format has its own places for them.
const IFD0_COPIES: [u16; 3] = [0x02BC, 0x83BB, 0x8649];

/// Whether one of the `IFD0_COPIES` of the EXIF (a TIFF structure) says the place: the first of each,
/// as readers take it.
pub fn exif_copies_have_place(t: &[u8]) -> bool {
    let copy = |tag: u16| {
        let little = crate::binary::tiff_order(t)?;
        let ifd0 = crate::binary::u32_at(t, 4, little)? as usize;
        let n = crate::binary::u16_at(t, ifd0, little).map(usize::from)?;
        let e = (0..n).map(|k| ifd0 + 2 + 12 * k).find(|e| crate::binary::u16_at(t, *e, little) == Some(tag))?;
        let at = value_at(t, e, little)?;
        t.get(at.start..at.end.min(t.len()))
    };
    let [xmp, iptc, irb] = IFD0_COPIES.map(copy);
    xmp.is_some_and(crate::xmp::has_place) || iptc.is_some_and(iim_has_place) || irb.is_some_and(crate::meta_write::irb_has_place)
}

/// The EXIF (a TIFF structure) without its GPS directory: every pointer to one taken out of the first
/// directory, the directory and the values it points to zeroed; and without its `IFD0_COPIES`.
/// Nothing moves, so every other offset stays right. `false` when it cannot be walked (not a TIFF
/// structure, a directory past the end of the block, more GPS fields than any file has): a place may
/// be left in it.
#[must_use]
pub fn exif_without_gps(t: &mut [u8]) -> bool {
    let Some((ifd0, first, gone)) = without_gps(t) else { return false };
    blank(t, gone);
    t[ifd0..ifd0 + first.len()].copy_from_slice(&first);
    true
}

/// What `exif_without_gps` writes: where the first directory is and its new bytes, as many as before, and
/// the parts to zero. All read before any is zeroed: a part may cover what says where another is.
fn without_gps(t: &[u8]) -> Option<(usize, Vec<u8>, Vec<Range<usize>>)> {
    /// The GPS fields looked at, those of every directory: a real file has one, of about thirty.
    const MOST: usize = 1 << 16;
    let little = crate::binary::tiff_order(t)?;
    let u16_at = |i: usize| crate::binary::u16_at(t, i, little);
    let u32_at = |i: usize| crate::binary::u32_at(t, i, little).map(|v| v as usize);
    let ifd0 = u32_at(4)?;
    let n = u16_at(ifd0).map(usize::from)?;
    let end = ifd0 + 2 + 12 * n;
    let (mut kept, mut gone, mut walked) = (Vec::new(), Vec::new(), 0);
    for e in (ifd0 + 2..end).step_by(12) {
        let whole = t.get(e..e + 12)?;
        match u16_at(e)? {
            0x8825 => {
                // The GPS directory: each value longer than 4 bytes and the directory itself, with its
                // "next" offset if the block goes on so far. One all past the end tells not where its
                // values are, which may be in the block (E.59).
                let gps = u32_at(e + 8)?;
                let m = u16_at(gps).map(usize::from)?;
                let after = gps + 2 + 12 * m;
                walked += m;
                if t.len() < after || walked > MOST {
                    return None;
                }
                gone.extend((gps + 2..after).step_by(12).filter_map(|f| value_at(t, f, little)));
                gone.push(gps..after + 4);
            }
            tag if IFD0_COPIES.contains(&tag) => gone.extend(value_at(t, e, little)),
            _ => kept.extend_from_slice(whole),
        }
    }
    let count = (kept.len() / 12) as u16;
    let count = if little { count.to_le_bytes() } else { count.to_be_bytes() };
    // The "next" offset follows the fields that stay, then zeros where the last ones were.
    let next = (end + 4).min(t.len());
    let mut first = [&count[..], &kept, &t[end..next]].concat();
    first.resize(next - ifd0, 0);
    Some((ifd0, first, gone))
}

/// Where the value of the directory entry at `e` is, when it is elsewhere in the block: longer than 4 bytes.
fn value_at(t: &[u8], e: usize, little: bool) -> Option<Range<usize>> {
    let u32_at = |i: usize| crate::binary::u32_at(t, i, little).map(|v| v as usize);
    let size = crate::binary::u16_at(t, e + 2, little).and_then(crate::binary::type_size)?;
    let len = size.saturating_mul(u32_at(e + 4)?);
    let at = u32_at(e + 8)?;
    (len > 4).then(|| at..at.saturating_add(len))
}

/// The `parts` of `t` zeroed, each byte once however many say it, but for the header of the block. How
/// many bytes that is.
fn blank(t: &mut [u8], mut parts: Vec<Range<usize>>) -> usize {
    parts.sort_unstable_by_key(|p| p.start);
    let (mut from, mut zeroed) = (8, 0);
    for p in parts {
        let part = p.start.max(from)..p.end.min(t.len());
        if let Some(d) = t.get_mut(part.clone()).filter(|d| !d.is_empty()) {
            d.fill(0);
            (from, zeroed) = (part.end, zeroed + part.len());
        }
    }
    zeroed
}

/// IPTC-IIM without the datasets of the place; the others as they were. What cannot be read
/// (a dataset cut short) is left out.
pub fn iim_without_place(iim: &[u8]) -> Vec<u8> {
    iim_with(iim, |record, dataset, _| !(record == 2 && IIM_PLACE.contains(&dataset)))
}

/// Whether the IPTC-IIM has datasets of the place, or something that cannot be read: more than the
/// zeros that pad it in a TIFF goes with `iim_without_place`.
pub fn iim_has_place(iim: &[u8]) -> bool {
    let new = iim_without_place(iim);
    iim.strip_prefix(&new[..]).is_none_or(|rest| rest.iter().any(|b| *b != 0))
}

/// IPTC-IIM without the preview of the picture (2:200 to 2:202) and the object itself (the records
/// from 7 on), nor any text that holds data (`texts::holds_data`); as `iim_without_place`.
pub fn iim_without_pictures(iim: &[u8]) -> Vec<u8> {
    iim_with(iim, |record, dataset, whole| record < 7 && !(record == 2 && (200..=202).contains(&dataset)) && !crate::encode::texts::holds_data(whole))
}

/// The datasets of `iim` that `keep` takes, by record, number and all their bytes.
fn iim_with(iim: &[u8], keep: impl Fn(u8, u8, &[u8]) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(iim.len());
    let mut i = 0;
    while i + 5 <= iim.len() && iim[i] == 0x1C {
        let (record, dataset) = (iim[i + 1], iim[i + 2]);
        let len = u16::from_be_bytes([iim[i + 3], iim[i + 4]]);
        // Extended lengths (top bit set) are for very large data, never a place.
        let (head, len) = if len & 0x8000 == 0 {
            (5, len as usize)
        } else {
            let k = usize::from(len & 0x7FFF);
            let Some(b) = iim.get(i + 5..i + 5 + k) else { break };
            (5 + k, b.iter().fold(0usize, |v, &x| v << 8 | usize::from(x)))
        };
        // An extended length is up to eight bytes, up to the largest number.
        let Some(next) = (i + head).checked_add(len) else { break };
        let Some(whole) = iim.get(i..next) else { break };
        if keep(record, dataset, whole) {
            out.extend_from_slice(whole);
        }
        i = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use exif::experimental::Writer;
    use exif::{Field, In, Rational, Tag, Value};

    /// #359: the line only with a cover box and everything kept, and only if the photo records
    /// its place; the metadata are not read again when the rest says no.
    #[test]
    fn place_warned_only_with_a_cover_and_all() {
        assert!(warn_place(true, Keep::All, || true));
        assert!(!warn_place(true, Keep::All, || false), "no place in the photo");
        for (cover, keep) in [(false, Keep::All), (true, Keep::NoPlace), (true, Keep::Nothing)] {
            assert!(!warn_place(cover, keep, || panic!("{cover} {keep:?}: the metadata read for nothing")), "{cover} {keep:?}");
        }
    }

    /// #359: an EXIF records the place with a position in its GPS directory (a phone's photo,
    /// without XMP); a GPS directory with only its version, or no GPS, does not.
        /// #359: the position of a photo whose EXIF has a part kamadak-exif rejects as a whole (a
    /// "next" link where none is expected, issue #68, as `Quebec City.jpg` of the test files): the
    /// yellow line of the editor must still know the photo records its place.
    #[test]
    fn place_in_an_exif_with_an_invalid_part() {
        let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
        // IFD0: GPSInfo at 26, no next directory.
        tiff.extend(b"\0\x01\x88\x25\0\x04\0\0\0\x01\0\0\0\x1a\0\0\0\0");
        // GPS directory: GPSLatitude, three rationals at 44, then a next directory where none is expected.
        tiff.extend(b"\0\x01\0\x02\0\x05\0\0\0\x03\0\0\0\x2c\0\0\0\x01");
        // A made-up place.
        for (n, d) in [(10u32, 1u32), (20, 1), (3000, 100)] {
            tiff.extend(n.to_be_bytes());
            tiff.extend(d.to_be_bytes());
        }
        assert!(exif::Reader::new().read_raw(tiff.clone()).is_err(), "rejected as a whole without continue_on_error");
        assert!(exif_has_position(&tiff));
    }

#[test]
    fn place_in_the_exif() {
        let img = image::DynamicImage::new_rgb8(8, 8);
        let place = |exif: Vec<u8>| crate::encode::Original::with_exif(img.clone(), Some(exif)).has_place(crate::encode::Format::Jpeg);
        for big in [false, true] {
            assert!(exif_has_position(&exif_with_gps(big)) && place(exif_with_gps(big)), "big endian {big}");
        }
        let f = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        for fields in [vec![f(Tag::Make, Value::Ascii(vec![b"Xiaomi".to_vec()])), f(Tag::GPSVersionID, Value::Byte(vec![2, 2, 0, 0]))], vec![f(Tag::Make, Value::Ascii(vec![b"Xiaomi".to_vec()]))]] {
            let mut w = Writer::new();
            fields.iter().for_each(|x| w.push_field(x));
            let mut out = std::io::Cursor::new(Vec::new());
            w.write(&mut out, true).unwrap();
            let exif = out.into_inner();
            assert!(!exif_has_position(&exif) && !place(exif), "{:?}", fields.iter().map(|f| f.tag).collect::<Vec<_>>());
        }
    }

    fn exif_with_gps(big_endian: bool) -> Vec<u8> {
        let f = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        // A made-up time and place.
        let fields = [
            f(Tag::Make, Value::Ascii(vec![b"Xiaomi".to_vec()])),
            f(Tag::Orientation, Value::Short(vec![1])),
            f(Tag::DateTimeOriginal, Value::Ascii(vec![b"2001:02:03 04:05:06".to_vec()])),
            f(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
            f(Tag::GPSLatitude, Value::Rational(vec![(10, 1).into(), (30, 1).into(), Rational::from((7, 1))])),
            f(Tag::GPSLongitude, Value::Rational(vec![(20, 1).into(), (15, 1).into(), Rational::from((36, 1))])),
        ];
        let mut w = Writer::new();
        fields.iter().for_each(|x| w.push_field(x));
        let mut out = std::io::Cursor::new(Vec::new());
        w.write(&mut out, !big_endian).unwrap();
        out.into_inner()
    }

    /// The GPS gone, its values zeroed in the bytes too; the rest read as before.
    #[test]
    fn gps_out_of_the_exif() {
        for big in [false, true] {
            let mut t = exif_with_gps(big);
            let len = t.len();
            let before = exif::Reader::new().read_raw(t.clone()).unwrap();
            assert!(before.get_field(Tag::GPSLatitude, In::PRIMARY).is_some());
            assert!(exif_without_gps(&mut t));
            assert_eq!(t.len(), len);
            let after = exif::Reader::new().read_raw(t.clone()).unwrap();
            assert!(after.fields().all(|f| f.ifd_num != In::PRIMARY || !matches!(f.tag.context(), exif::Context::Gps)), "{:?}", after.fields().map(|f| f.tag).collect::<Vec<_>>());
            assert_eq!(after.get_field(Tag::Make, In::PRIMARY).map(|f| f.display_value().to_string()), Some("\"Xiaomi\"".into()));
            assert!(after.get_field(Tag::DateTimeOriginal, In::PRIMARY).is_some());
            assert!(after.get_field(Tag::Orientation, In::PRIMARY).is_some());
            // 10/1, 30/1, 7/1 written as rationals: not in the bytes any more.
            let rational = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
            let lat: Vec<u8> = [10, 1, 30, 1, 7, 1].iter().flat_map(|&v| rational(v)).collect();
            assert!(!t.windows(lat.len()).any(|w| w == lat));
            assert!(!t.windows(2).any(|w| w == b"N\0"));
        }
        // N15.d2: made by hand, two pointers to a GPS directory in the first one, the second cut
        // short of its "next" offset by the end of the block, the first with a value that says it
        // goes past it. Made-up places.
        for big in [false, true] {
            let (short, long) = (|v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() }, |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() });
            let entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| [&short(tag)[..], &short(kind), &long(count), &value].concat();
            let place = |d: u32| [d, 1, 30, 1, 7, 1].iter().flat_map(|&v| long(v)).collect::<Vec<u8>>();
            let (first, second) = (place(45), place(46));
            // The first directory from 8 to 50, the two values at 50 and 130, theirs at 74 and 154.
            let mut t = [if big { &b"MM\0*"[..] } else { b"II*\0" }, &long(8), &short(3)].concat();
            t.extend([entry(0x010F, 2, 4, *b"Abc\0"), entry(0x8825, 4, 1, long(74)), entry(0x8825, 4, 1, long(154))].concat());
            t.extend(long(0));
            t.extend(&first);
            t.extend([&short(1)[..], &entry(2, 5, 3, long(50)), &long(0)].concat());
            t.resize(130, 0);
            t.extend(&second);
            t.extend([&short(1)[..], &entry(2, 5, 30, long(130))].concat());
            assert!(exif_without_gps(&mut t));
            let left = |v: &[u8]| t.windows(12).any(|w| w == &v[..12]);
            assert!(!left(&first) && !left(&second), "big endian {big}: {t:?}");
            let read = crate::meta::lenient(|r| r.read_raw(t.clone())).unwrap();
            assert_eq!(read.fields().map(|f| f.tag).collect::<Vec<_>>(), [Tag::Make], "big endian {big}");
        }
        // Not a TIFF, or without GPS: as it was.
        let mut junk = b"nothing here".to_vec();
        assert!(!exif_without_gps(&mut junk));
        assert_eq!(junk, b"nothing here");
    }

    /// A TIFF structure made up, in the byte order `big`: its first directory with `entries` (tag, type,
    /// count, value), none after it, then `rest`.
    fn exif_of(big: bool, entries: &[(u16, u16, u32, [u8; 4])], rest: &[u8]) -> Vec<u8> {
        let short = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let long = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let entries: Vec<u8> = entries.iter().flat_map(|(tag, kind, count, value)| [&short(*tag)[..], &short(*kind), &long(*count), value].concat()).collect();
        [if big { &b"MM\0*"[..] } else { b"II*\0" }, &long(8), &short((entries.len() / 12) as u16), &entries, &long(0), rest].concat()
    }

    /// EXIFAPPOSTA: an EXIF made by hand so that what goes covers what says where the position is: a copy
    /// of the XMP "in" the GPS pointer, in the GPS directory or in all the start of the block, or the
    /// value of a first GPS directory in a second one. The position goes from the bytes all the same,
    /// and the rest is read. A made-up place.
    #[test]
    fn place_out_of_an_exif_that_covers_its_own_parts() {
        for big in [false, true] {
            let long = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
            let short = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
            let latitude = [10, 1, 30, 1, 7, 1].map(long).concat();
            // A directory of one value, three fractions at `at`, and none after it.
            let gps = |at: u32| [&short(1)[..], &short(2), &short(5), &long(3), &long(at), &long(0)].concat();
            let make = (0x010F, 2, 4, *b"Abc\0");
            let check = |what: &str, mut t: Vec<u8>| {
                let len = t.len();
                assert!(crate::binary::find(&t, &latitude).is_some());
                assert!(exif_without_gps(&mut t), "{what}, big endian {big}");
                assert_eq!(t.len(), len);
                assert!(!t.windows(12).any(|w| w == &latitude[..12] || w == &latitude[12..]), "{what}, big endian {big}: the position is in the bytes: {t:?}");
                let read = crate::meta::lenient(|r| r.read_raw(t.clone())).map(|e| e.fields().map(|f| f.tag).collect::<Vec<_>>());
                assert_eq!(read, Some(vec![Tag::Make]), "{what}, big endian {big}");
            };
            // The first directory from 8 to 50, its third entry at 34; the GPS one from 50 to 68.
            for (what, at, len) in [("the pointer", 34, 12), ("the directory", 50, 18), ("the start", 0, 50)] {
                check(what, exif_of(big, &[make, (0x02BC, 7, len, long(at)), (0x8825, 4, 1, long(50))], &[gps(68), latitude.clone()].concat()));
            }
            // A second GPS directory from 68 to 86, all in the value of the first (up to 92).
            check("a second directory", exif_of(big, &[make, (0x8825, 4, 1, long(50)), (0x8825, 4, 1, long(68))], &[gps(68), gps(92), vec![0; 6], latitude.clone()].concat()));
        }
    }

    /// EXIFAPPOSTA: pointers by the thousand to GPS directories of thousands of fields are more than any
    /// file has: not walked to the end, and the block goes whole. Here two, of 40000 fields made up.
    #[test]
    fn an_exif_with_too_many_gps_fields_is_not_walked() {
        let fields = [&40_000u16.to_le_bytes()[..], &[0; 12].repeat(40_000), &[0; 4]].concat();
        let pointer = |at: u32| (0x8825, 4, 1, at.to_le_bytes());
        let mut one = exif_of(false, &[pointer(26)], &fields);
        assert!(exif_without_gps(&mut one));
        let mut two = exif_of(false, &[pointer(38), pointer(38)], &fields);
        assert!(!exif_without_gps(&mut two));
    }

    /// EXIFAPPOSTA: fields by the thousand whose value is the whole block zero each byte once, not the
    /// block again for each; the header stays, and what is past the end is not touched.
    #[test]
    fn parts_zeroed_once() {
        let mut t = [1; 100];
        let parts = [vec![0..100; 1000], vec![50..usize::MAX, 200..300, 99..99]].concat();
        assert_eq!(blank(&mut t, parts), 92);
        assert!(t[..8] == [1; 8] && t[8..] == [0; 92]);
        let mut t = [1; 20];
        assert_eq!(blank(&mut t, vec![14..16, 10..12, 11..13]), 5);
        assert_eq!(t, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1, 1, 1, 1]);
    }

    /// LUOGOHDR: the place only in a copy of the XMP, of the IPTC or of the Photoshop block inside the
    /// EXIF is said by the yellow line; copies without one are not, nor those of a picture changed,
    /// whose EXIF is written again without them. A made-up place.
    #[test]
    fn place_in_the_copies_inside_the_exif() {
        use crate::encode::{Format, Original};
        use crate::meta_write::resource;
        use crate::xmp::tests::{SAMPLE, iim};
        let asked = |exif: &[u8], edited: bool| {
            let original = Original::with_exif(image::DynamicImage::new_rgb8(2, 2), Some(exif.to_vec())).changed(edited);
            [Format::Jpeg, Format::Png, Format::Webp].map(|f| original.has_place(f))
        };
        let (placed, plain) = (iim(&[(80, "Ann"), (90, "Sampletown")]), iim(&[(80, "Ann")]));
        for big in [false, true] {
            for (tag, with, without) in [(0x02BC, PLACED_XMP.as_bytes().to_vec(), SAMPLE.as_bytes().to_vec()), (0x83BB, placed.clone(), plain.clone()), (0x8649, resource(1028, &placed), resource(1028, &plain))] {
                for (copy, said) in [(with, true), (without, false)] {
                    // The first directory from 8 to 38, the copy after it.
                    let at = if big { 38u32.to_be_bytes() } else { 38u32.to_le_bytes() };
                    let exif = exif_of(big, &[(0x010F, 2, 4, *b"Abc\0"), (tag, 7, copy.len() as u32, at)], &copy);
                    assert_eq!(asked(&exif, false), [said; 3], "{tag:#x}, big endian {big}");
                    assert_eq!(asked(&exif, true), [false; 3], "{tag:#x}, big endian {big}, a picture changed");
                }
            }
        }
    }

    /// The metadata of a TIFF copied whole into the EXIF, as `exiftool -tagsfromfile` does: XMP, IPTC
    /// and the Photoshop block in its first directory go with the place, and stay with everything.
    #[test]
    fn copies_out_of_the_exif() {
        use crate::encode::{Format, Options, Original};
        let image = image::DynamicImage::new_rgb8(2, 2);
        // Made up, each as long as a multiple of four: one is counted in longs.
        let values: [&[u8]; 3] = [b"xmp Sampletown A", b"iptc Sampletown ", b"8BIM Sampletown "];
        for big in [false, true] {
            let (short, long) = (|v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() }, |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() });
            let entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| [&short(tag)[..], &short(kind), &long(count), &value].concat();
            // The first directory from 8 to 74, the three values after it.
            let mut exif = [if big { &b"MM\0*"[..] } else { b"II*\0" }, &long(8), &short(5)].concat();
            exif.extend([entry(0x010F, 2, 4, *b"Abc\0"), entry(0x02BC, 1, 16, long(74)), entry(0x83BB, 4, 4, long(90)), entry(0x8649, 7, 16, long(106)), entry(0xC4A5, 7, 4, *b"kept")].concat());
            exif.extend(long(0));
            exif.extend(values.concat());
            let mut without = exif.clone();
            assert!(exif_without_gps(&mut without) && without.len() == exif.len());
            assert!(crate::binary::find(&without, b"Sampletown").is_none(), "big endian {big}");
            let read = crate::meta::lenient(|r| r.read_raw(without.clone())).unwrap();
            assert_eq!(read.fields().map(|f| f.tag.number()).collect::<Vec<_>>(), [0x010F, 0xC4A5], "big endian {big}");
            for format in [Format::Jpeg, Format::Png, Format::Webp] {
                let held = |meta| {
                    let options = Options { format, meta, webp_lossless: true, ..Options::default() };
                    let file = Original::with_exif(image.clone(), Some(exif.clone())).encode(&options).unwrap();
                    (crate::binary::find(&file, b"Sampletown").is_some(), crate::binary::find(&file, b"Abc").is_some())
                };
                assert_eq!((held(Keep::All), held(Keep::NoPlace)), ((true, true), (false, true)), "{format:?}, big endian {big}");
            }
        }
    }

    /// Audit N15.1: the EXIF of a WebP written with the start of a JPEG's segment ("Exif", two
    /// zeros) before it, as some programs do: the copy without the place kept the position, and the
    /// copies had an EXIF nobody read. One that cannot be walked goes whole with the place.
    #[test]
    fn place_out_of_an_exif_with_a_start_of_its_own() {
        use crate::encode::{Format, Options, Original};
        let image = image::DynamicImage::new_rgb8(2, 2);
        let formats = [Format::Webp, Format::Png, Format::Jpeg];
        let options = |format, meta| Options { format, meta, webp_lossless: true, ..Options::default() };
        for big in [false, true] {
            let exif = exif_with_gps(big);
            let place: Vec<u8> = [10u32, 1, 30, 1, 7, 1].iter().flat_map(|&v| if big { v.to_be_bytes() } else { v.to_le_bytes() }).collect();
            let held = |file: &[u8]| crate::binary::find(file, &place).is_some();
            let mut webp = Original::with_exif(image.clone(), Some(exif.clone())).encode(&options(Format::Webp, Keep::All)).unwrap();
            // Six bytes more, in the chunk and in the whole.
            let at = crate::binary::find(&webp, b"EXIF").unwrap();
            for length in [4, at + 4] {
                let more = u32::from_le_bytes(webp[length..length + 4].try_into().unwrap()) + 6;
                webp[length..length + 4].copy_from_slice(&more.to_le_bytes());
            }
            webp.splice(at + 8..at + 8, *b"Exif\0\0");
            assert!(held(&webp));
            let original = Original::with_meta_of(image.clone(), &webp, "a.webp");
            for format in formats {
                assert!(original.has_place(format), "{format:?}");
                assert!(!held(&original.encode(&options(format, Keep::NoPlace)).unwrap()), "{format:?}, big endian {big}: the place is still there");
                let all = original.encode(&options(format, Keep::All)).unwrap();
                let read = crate::meta::read(&crate::meta::exif_chunk(&all).unwrap()).unwrap();
                assert!(read.gps.is_some() && read.fields.iter().any(|f| f.2 == "Xiaomi"), "{format:?}, big endian {big}: the EXIF of the copy is not read");
            }
            // With a start nobody knows.
            let unknown = Original::with_exif(image.clone(), Some([&b"made up"[..], &exif].concat()));
            for format in formats {
                assert!(unknown.has_place(format) && !held(&unknown.encode(&options(format, Keep::NoPlace)).unwrap()), "{format:?}, not a TIFF structure");
            }
        }
    }

    /// The place in the Photoshop block: the copies of the EXIF (1058, 1059) and of the XMP (1060) go,
    /// with an IPTC in the block or without; the rest as it was.
    #[test]
    fn place_out_of_the_photoshop_block() {
        use crate::meta_write::{irb_has_place, irb_without_place, resource};
        let (own, iptc) = (resource(1034, &[1]), [resource(1028, &crate::xmp::tests::iim(&[(80, "Ann")])), resource(1061, &[9; 16])].concat());
        let copies = [resource(1058, &exif_with_gps(false)), resource(1059, &exif_with_gps(true)), resource(1060, PLACED_XMP.as_bytes())];
        for copy in &copies {
            for iptc in [&[][..], &iptc] {
                let irb = [&own[..], copy, iptc].concat();
                assert_eq!(irb_without_place(&irb), Some([&own[..], iptc].concat()));
                assert!(irb_has_place(&irb));
            }
        }
        assert_eq!(irb_without_place(&copies.concat()), None);
        // Copies without a place go too, but are not said to have one; those that cannot be read are.
        let mut no_gps = exif_with_gps(false);
        assert!(exif_without_gps(&mut no_gps));
        assert!(!irb_has_place(&[resource(1058, &no_gps), resource(1060, crate::xmp::tests::SAMPLE.as_bytes())].concat()));
        assert!(irb_has_place(&resource(1058, b"made up")) && irb_has_place(&resource(1060, b"<made up")));
    }

    /// The place out of every IPTC of a Photoshop block, not of the first alone; the digest goes
    /// with the change, and stays without one.
    #[test]
    fn place_out_of_every_iptc_of_a_block() {
        use crate::meta_write::{irb_has_place, irb_without_place, resource};
        let iptc = |fields: &[(u8, &str)]| resource(1028, &crate::xmp::tests::iim(fields));
        let (plain, placed) = (iptc(&[(80, "Ann")]), iptc(&[(80, "Bob"), (90, "Sampletown"), (101, "Sampleland")]));
        let (cleaned, digest, own) = (iptc(&[(80, "Bob")]), resource(1061, &[9; 16]), resource(1034, &[1]));
        for (irb, left) in [
            ([&plain[..], &placed, &digest, &own].concat(), [&plain[..], &cleaned, &own].concat()),
            ([&placed[..], &placed, &own].concat(), [&cleaned[..], &cleaned, &own].concat()),
            ([&plain[..], &iptc(&[(90, "Sampletown")]), &own].concat(), [&plain[..], &own].concat()),
        ] {
            assert_eq!(irb_without_place(&irb), Some(left.clone()));
            assert!(irb_has_place(&irb) && !irb_has_place(&left));
        }
        // Without a place as it was, padded with zeros as in a TIFF too.
        let padded = resource(1028, &[&crate::xmp::tests::iim(&[(80, "Ann")])[..], &[0; 3]].concat());
        for iptc in [plain, padded] {
            let no_place = [&iptc[..], &digest, &own].concat();
            assert_eq!(irb_without_place(&no_place).as_ref(), Some(&no_place));
            assert!(!irb_has_place(&no_place));
        }
    }

    /// A made-up position, in the open sea, and city.
    const PLACED_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E" photoshop:City="Sampletown"/></rdf:RDF></x:xmpmeta>"#;

    /// The place only in the Photoshop block of a JPEG or of a TIFF, copied to every format that has
    /// metadata, as it is and turned: gone without the place, said by the yellow line; the whole
    /// block there with everything kept.
    #[test]
    fn place_of_the_photoshop_block_in_no_copy() {
        use crate::encode::{Format, Options, Original};
        use crate::meta_write::{JPEG_PHOTOSHOP, irb_has_place, resource};
        use crate::transform::{Op, Turn};
        use image::ImageDecoder;
        let image = image::DynamicImage::new_rgb8(16, 8);
        let irb = |file: &[u8]| {
            let mut d = image::ImageReader::new(std::io::Cursor::new(file)).with_guessed_format().unwrap().into_decoder().unwrap();
            crate::meta_write::read(file, Some(&mut d as &mut dyn ImageDecoder)).irb
        };
        let options = |format, meta| Options { format, meta, ..Options::default() };
        let latitude = [10u32, 1, 30, 1, 7, 1].map(u32::to_le_bytes).concat();
        let bare = Original::with_exif(image.clone(), None).encode(&options(Format::Jpeg, Keep::All)).unwrap();
        let kept = resource(1034, &[1]);
        let placed = crate::xmp::tests::iim(&[(80, "Bob"), (90, "Sampletown")]);
        let two = [resource(1028, &crate::xmp::tests::iim(&[(80, "Anna")])), resource(1028, &placed)].concat();
        for place in [resource(1058, &exif_with_gps(false)), resource(1060, PLACED_XMP.as_bytes()), two] {
            let block = [&kept[..], &place].concat();
            let body = [JPEG_PHOTOSHOP, &block].concat();
            let jpeg = [&bare[..2], &[0xFF, 0xED], &((body.len() + 2) as u16).to_be_bytes(), &body, &bare[2..]].concat();
            // The same block in the tag of a TIFF, by another writer than the program's.
            let mut tiff = std::io::Cursor::new(Vec::new());
            let mut e = tiff::encoder::TiffEncoder::new(&mut tiff).unwrap();
            let mut t = e.new_image::<tiff::encoder::colortype::RGB8>(16, 8).unwrap();
            t.encoder().write_tag(tiff::tags::Tag::Unknown(34377), &block[..]).unwrap();
            t.write_data(image.as_bytes()).unwrap();
            let tiff = tiff.into_inner();
            for (file, name) in [(&jpeg, "a.jpg"), (&tiff, "a.tif")] {
                let original = Original::with_meta_of(image.clone(), file, name);
                assert_eq!(irb(file).as_ref(), Some(&block), "{name}");
                for format in [Format::Jpeg, Format::Png, Format::Tiff, Format::Webp, Format::Pdf] {
                    for turn in [Turn::default(), Turn::default().then(Op::Cw)] {
                        let shared = original.encode(&Options { turn, ..options(format, Keep::NoPlace) }).unwrap();
                        for text in [&b"Sampletown"[..], b"12,20.74N", &latitude] {
                            assert!(crate::binary::find(&shared, text).is_none(), "{name} to {format:?}: the place is still there");
                        }
                        if matches!(format, Format::Jpeg | Format::Png | Format::Tiff) {
                            let left = irb(&shared).unwrap();
                            assert!(!irb_has_place(&left) && left.starts_with(&kept), "{name} to {format:?}");
                        }
                    }
                    assert!(original.has_place(format), "{name} to {format:?}");
                    if matches!(format, Format::Jpeg | Format::Png) {
                        let whole = original.encode(&options(format, Keep::All)).unwrap();
                        assert_eq!(irb(&whole).as_ref(), Some(&block), "{name} to {format:?}: everything kept");
                    }
                }
            }
        }
    }

    #[test]
    fn place_out_of_the_iptc() {
        let ds = |n: u8, v: &str| [&[0x1C, 2, n][..], &(v.len() as u16).to_be_bytes(), v.as_bytes()].concat();
        let iim = [ds(0, "\0\x04"), ds(80, "Ann"), ds(90, "Sampletown"), ds(101, "Italy"), ds(25, "sea"), ds(92, "Porto")].concat();
        assert_eq!(iim_without_place(&iim), [ds(0, "\0\x04"), ds(80, "Ann"), ds(25, "sea")].concat());
        assert_eq!(iim_without_place(&iim[..iim.len() - 2]), [ds(0, "\0\x04"), ds(80, "Ann"), ds(25, "sea")].concat(), "cut short");
    }

    /// #275: an extended length of eight bytes `FF` (the largest number) added to where the field
    /// starts went past the largest number: a panic in a debug build. Read as a field cut short.
    #[test]
    fn iptc_extended_length_too_large() {
        let ds = |n: u8, v: &str| [&[0x1C, 2, n][..], &(v.len() as u16).to_be_bytes(), v.as_bytes()].concat();
        let huge = [&[0x1C, 2, 5, 0x80, 8][..], &[0xFF; 8], b"caption"].concat();
        let iim = [ds(80, "Ann"), huge].concat();
        assert_eq!(iim_without_place(&iim), ds(80, "Ann"));
    }
}
