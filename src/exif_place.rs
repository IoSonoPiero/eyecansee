//! The position of a photo's sidecar (#24) in the EXIF of its copy, for the photos that are not
//! RAW (those have it from `raw_meta::read_placed`): the copy's XMP had the sidecar's position and
//! its EXIF still the camera's, two places in one file, and most programs read the EXIF (Piero,
//! 17/11, altitude). Only the GPS directory changes: a new one is written at the end of the block
//! and pointed to, the old one is blanked, nothing else moves, so every offset (the maker note's too) stays right, as
//! `density::exif_with` does for the resolution (`binary::push_main_directory`).

use crate::binary;
use crate::raw_meta::Place;

const GPS_POINTER: u16 = 0x8825;
/// Latitude and longitude, with their N/S and E/W.
const POSITION: [u16; 4] = [1, 2, 3, 4];
/// Altitude and above or below sea level.
const ALTITUDE: [u16; 2] = [5, 6];
const BYTE: u16 = 1;
const ASCII: u16 = 2;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;

/// Nearer than this (degrees, about 30 m) the sidecar's position is the camera's rounded: the XMP
/// writes minutes with two decimals (`12,20.74N`, 18 m), a phone's EXIF to the hundredth of a
/// second. The camera's, more exact, stays.
const SAME_PLACE: f64 = 0.0003;
/// The same for the altitude, in metres (`413/5` in a sidecar for the camera's 82.69).
const SAME_HEIGHT: f64 = 0.5;

/// The TIFF block `t` with the position `place` where it differs from the camera's: the camera's
/// altitude kept when the sidecar has none, or only rounds it. `None` for a block not readable
/// (its GPS directory too), and when nothing would change.
pub fn placed(t: &[u8], place: Place) -> Option<Vec<u8>> {
    let (camera, height) = camera_place(t);
    let ((lat, lon), alt) = place;
    let moved = camera.is_none_or(|(a, b)| (a - lat).abs() > SAME_PLACE || (b - lon).abs() > SAME_PLACE);
    let alt = alt.filter(|a| height.is_none_or(|h| (h - a).abs() > SAME_HEIGHT));
    if !moved && alt.is_none() {
        return None;
    }
    // The camera's position kept where only the altitude changes.
    let (lat, lon) = if moved { (lat, lon) } else { camera.unwrap_or((lat, lon)) };
    write(t, ((lat, lon), alt))
}

/// The position and altitude the EXIF `t` has, as `kamadak-exif` reads them.
fn camera_place(t: &[u8]) -> (Option<(f64, f64)>, Option<f64>) {
    let Ok(e) = exif::Reader::new().read_raw(t.to_vec()) else { return (None, None) };
    let num = |tag: exif::Tag| e.get_field(tag, exif::In::PRIMARY).map(|f| f.value.clone());
    let degrees = |tag, side: exif::Tag, minus: &str| match num(tag) {
        Some(exif::Value::Rational(v)) if v.len() == 3 => {
            let d = v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0;
            let neg = matches!(num(side), Some(exif::Value::Ascii(a)) if a.first().is_some_and(|s| s.starts_with(minus.as_bytes())));
            Some(if neg { -d } else { d })
        }
        _ => None,
    };
    let lat = degrees(exif::Tag::GPSLatitude, exif::Tag::GPSLatitudeRef, "S");
    let lon = degrees(exif::Tag::GPSLongitude, exif::Tag::GPSLongitudeRef, "W");
    let below = matches!(num(exif::Tag::GPSAltitudeRef), Some(exif::Value::Byte(b)) if b.first() == Some(&1));
    let height = match num(exif::Tag::GPSAltitude) {
        Some(exif::Value::Rational(v)) if !v.is_empty() => Some(if below { -v[0].to_f64() } else { v[0].to_f64() }),
        _ => None,
    };
    (lat.zip(lon), height)
}

/// `t` with the position and, if any, the altitude written.
fn write(t: &[u8], ((lat, lon), alt): Place) -> Option<Vec<u8>> {
    let little = binary::tiff_order(t)?;
    let tag = |e: &[u8]| binary::tag(e, little);
    let long = |v: u32| binary::long(v, little);
    let entries_at = |ifd: usize| -> Option<Vec<Vec<u8>>> {
        let n = binary::u16_at(t, ifd, little)? as usize;
        Some(t.get(ifd + 2..ifd + 2 + 12 * n)?.chunks(12).map(<[u8]>::to_vec).collect())
    };
    let ifd0 = binary::u32_at(t, 4, little)? as usize;
    let main = entries_at(ifd0)?;
    let pointer = main.iter().position(|e| tag(e) == GPS_POINTER);
    let (old_at, old) = match pointer.and_then(|i| binary::u32_at(&main[i], 8, little)).map(|at| at as usize) {
        // One that goes past the end, or is all past it, cannot be blanked: the block stays as it is, not to
        // be walked, and without the place it is left out whole (`meta_strip::exif_without_gps`; R34.1, E.59).
        Some(at) => (at, entries_at(at)?),
        None => Default::default(),
    };
    let gone = |tag: u16| POSITION.contains(&tag) || (alt.is_some() && ALTITUDE.contains(&tag));
    let mut out = t.to_vec();
    // The old directory and the values that go are blanked: no field leads to them any more, and the
    // camera's position would stay in the file unseen (audit N14.1).
    let dir = ifd0..ifd0 + 6 + 12 * main.len();
    let mut blank = |at: usize, len: usize| {
        let end = at.saturating_add(len).min(t.len());
        if at >= 8 && at < end && (end <= dir.start || at >= dir.end) {
            out[at..end].fill(0);
        }
    };
    if !old.is_empty() {
        for e in old.iter().filter(|e| gone(tag(e))) {
            let size = |i: usize| binary::u32_at(e, i, little).map_or(0, |v| v as usize);
            let len = binary::u16_at(e, 2, little).and_then(binary::type_size).unwrap_or(0).saturating_mul(size(4));
            // Three fractions take 24 bytes: a length that is not true does not blank the rest.
            if len > 4 {
                blank(size(8), len.min(64));
            }
        }
        blank(old_at, 6 + 12 * old.len());
    }
    if out.len() % 2 == 1 {
        out.push(0);
    }
    // The values that do not fit in an entry, then the entries.
    let mut data = |values: Vec<u32>| {
        let at = out.len() as u32;
        out.extend(values.into_iter().flat_map(long));
        at
    };
    let degrees = |v: f64| dms(v).into_iter().flat_map(|(n, d)| [n, d]).collect();
    let (lat_at, lon_at) = (data(degrees(lat)), data(degrees(lon)));
    let alt_at = alt.map(|a| data(vec![(a.abs() * 100.0).round() as u32, 100]));
    let entry = |tag: u16, ty: u16, count: u32, value: [u8; 4]| binary::entry(tag, ty, count, value, little);
    let side = |v: f64, plus: u8, minus: u8| [if v < 0.0 { minus } else { plus }, 0, 0, 0];
    let mut list: Vec<Vec<u8>> = old.into_iter().filter(|e| !gone(tag(e))).collect();
    if !list.iter().any(|e| tag(e) == 0) {
        list.push(entry(0, BYTE, 4, [2, 3, 0, 0]));
    }
    list.extend([entry(1, ASCII, 2, side(lat, b'N', b'S')), entry(2, RATIONAL, 3, long(lat_at)), entry(3, ASCII, 2, side(lon, b'E', b'W')), entry(4, RATIONAL, 3, long(lon_at))]);
    if let (Some(a), Some(at)) = (alt, alt_at) {
        list.extend([entry(5, BYTE, 1, [u8::from(a < 0.0), 0, 0, 0]), entry(6, RATIONAL, 1, long(at))]);
    }
    let gps = binary::push_directory(&mut out, list, &[0; 4], little);
    match pointer {
        // The pointer's value is in its entry: changed where it is.
        Some(i) => {
            let at = ifd0 + 2 + 12 * i + 8;
            out[at..at + 4].copy_from_slice(&long(gps));
        }
        // No GPS before: a new main directory with the pointer, at the end.
        None => {
            let next = t.get(ifd0 + 2 + 12 * main.len()..ifd0 + 6 + 12 * main.len())?.to_vec();
            let mut list = main;
            list.push(entry(GPS_POINTER, LONG, 1, long(gps)));
            binary::push_main_directory(&mut out, list, &next, little);
        }
    }
    Some(out)
}

/// Degrees, minutes and seconds of `v` (its side apart) as EXIF writes them, each a numerator
/// and a denominator: seconds in thousandths. `raw_meta::placed` writes them so too.
pub(crate) fn dms(v: f64) -> [(u32, u32); 3] {
    dms_in(v, 1000)
}

/// `dms` with the seconds in `parts` of a second (`video_frame::exif` writes ten-thousandths).
/// The whole value is rounded once, to a part of a second, and then divided: rounding the
/// seconds alone wrote `10° 59' 60"` for 10.99999999 and `20' 60"` for 10.35, whose minutes are
/// 20.999999999 as a float.
pub(crate) fn dms_in(v: f64, parts: u32) -> [(u32, u32); 3] {
    let second = u64::from(parts);
    let (minute, degree) = (60 * second, 3600 * second);
    // Not a number is 0, and a value too large stops at the largest: `as` does both.
    let all = (v.abs() * degree as f64).round() as u64;
    let d = u32::try_from(all / degree).unwrap_or(u32::MAX);
    [(d, 1), ((all % degree / minute) as u32, 1), ((all % minute) as u32, parts)]
}

/// The place of the XMP of a `sidecar`, as `placed` takes it; `None` without a position.
pub fn of_sidecar(sidecar: &[u8]) -> Option<Place> {
    let f = crate::xmp_fields::read(sidecar);
    Some((f.gps?, f.altitude))
}

#[cfg(test)]
mod tests {
    use super::*;
    use exif::{Field, In, Rational, Tag, Value};

    fn field(tag: Tag, value: Value) -> Field {
        Field { tag, ifd_num: In::PRIMARY, value }
    }

    fn get(t: &[u8], tag: Tag) -> Option<String> {
        let e = exif::Reader::new().read_raw(t.to_vec()).ok()?;
        e.get_field(tag, In::PRIMARY).map(|f| f.display_value().to_string())
    }

    /// The camera's position replaced by the sidecar's, the altitude too; the other fields (one
    /// with its value after the entries, as the maker's name) still read.
    #[test]
    fn the_sidecar_position_in_the_exif() {
        for little in [true, false] {
            let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
            let r = |n, d| Rational { num: n, denom: d };
            // Made-up positions, in the open sea.
            let fields = [
                field(Tag::Make, ascii("Google camera")),
                field(Tag::GPSLatitudeRef, ascii("N")),
                field(Tag::GPSLatitude, Value::Rational(vec![r(30, 1), r(15, 1), r(2543, 100)])),
                field(Tag::GPSLongitudeRef, ascii("W")),
                field(Tag::GPSLongitude, Value::Rational(vec![r(45, 1), r(30, 1), r(147, 10)])),
                field(Tag::GPSAltitude, Value::Rational(vec![r(8269, 100)])),
                field(Tag::GPSImgDirection, Value::Rational(vec![r(312, 1)])),
            ];
            let t = crate::meta::write_exif(&fields, little).unwrap();
            let out = placed(&t, ((12.345678, 67.875), Some(95.0))).unwrap();
            assert_eq!(get(&out, Tag::GPSLatitude).unwrap(), "12 deg 20 min 44.441 sec");
            assert_eq!((get(&out, Tag::GPSLatitudeRef).unwrap(), get(&out, Tag::GPSLongitudeRef).unwrap()), ("N".to_string(), "E".to_string()));
            assert_eq!(get(&out, Tag::GPSLongitude).unwrap(), "67 deg 52 min 30 sec");
            assert_eq!(get(&out, Tag::GPSAltitude).unwrap(), "95");
            // An altitude that only rounds the camera's (82.6 for 82.69): the camera's stays.
            assert_eq!(get(&placed(&t, ((12.345678, 67.875), Some(82.6))).unwrap(), Tag::GPSAltitude).unwrap(), "82.69");
            assert_eq!(get(&out, Tag::GPSImgDirection).unwrap(), "312", "the other GPS fields stay");
            assert_eq!(get(&out, Tag::Make).unwrap(), "\"Google camera\"");
            // Without an altitude in the sidecar, the camera's stays.
            assert_eq!(get(&placed(&t, ((-1.5, -2.0), None)).unwrap(), Tag::GPSAltitude).unwrap(), "82.69");
        }
    }

    /// A sidecar that only rounds the camera's values (`12,20.74N`, `413/5`) changes nothing: the
    /// camera's are more exact. A new altitude alone keeps the camera's position.
    #[test]
    fn a_rounded_copy_changes_nothing() {
        let r = |n, d| Rational { num: n, denom: d };
        let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
        // Made-up position, in the open sea.
        let fields = [
            field(Tag::GPSLatitudeRef, ascii("N")),
            field(Tag::GPSLatitude, Value::Rational(vec![r(12, 1), r(20, 1), r(4444, 100)])),
            field(Tag::GPSLongitudeRef, ascii("E")),
            field(Tag::GPSLongitude, Value::Rational(vec![r(67, 1), r(52, 1), r(3012, 100)])),
            field(Tag::GPSAltitude, Value::Rational(vec![r(8269, 100)])),
        ];
        let t = crate::meta::write_exif(&fields, true).unwrap();
        let (lat, lon) = (12.0 + 20.74 / 60.0, 67.0 + 52.5 / 60.0);
        assert!(placed(&t, ((lat, lon), Some(82.6))).is_none());
        let higher = placed(&t, ((lat, lon), Some(120.0))).unwrap();
        assert_eq!(get(&higher, Tag::GPSAltitude).unwrap(), "120");
        assert_eq!(get(&higher, Tag::GPSLatitude).unwrap(), "12 deg 20 min 44.44 sec", "the camera's position, exact");
    }

    /// An EXIF without GPS gets one, its other fields kept.
    #[test]
    fn a_gps_directory_where_there_was_none() {
        let t = crate::meta::write_exif(&[field(Tag::Make, Value::Ascii(vec![b"Maker name".to_vec()]))], true).unwrap();
        // Made-up position, in the open sea.
        let out = placed(&t, ((-33.5, 95.25), Some(-3.0))).unwrap();
        assert_eq!((get(&out, Tag::GPSLatitudeRef).unwrap(), get(&out, Tag::GPSLongitudeRef).unwrap()), ("S".to_string(), "E".to_string()));
        assert_eq!(get(&out, Tag::GPSAltitudeRef).unwrap(), "below sea level");
        assert_eq!(get(&out, Tag::Make).unwrap(), "\"Maker name\"");
        assert!(placed(b"not a tiff", ((0.0, 0.0), None)).is_none());
    }

    /// Minutes and seconds never reach 60 (a value that rounds up to them is a minute, or a
    /// degree, more), and the position read back is the one given, to half a part of a second
    /// (thousandths, and the ten-thousandths of a video's frame): every whole minute, where the
    /// fraction often falls just under it, and values spread between them, on both sides.
    #[test]
    fn minutes_and_seconds_under_sixty() {
        for parts in [1000, 10_000] {
            let whole = (0..180).flat_map(|d| (0..60).map(move |m| f64::from(d) + f64::from(m) / 60.0));
            let spread = (0..200_000).map(|i| f64::from(i) * 0.000_899_999_7);
            for v in whole.chain(spread).flat_map(|v| [v, -v]) {
                let [(d, 1), (m, 1), (s, per)] = dms_in(v, parts) else { panic!("{v}: {:?}", dms_in(v, parts)) };
                assert!(m < 60 && s < 60 * parts && per == parts, "{v}: {d}° {m}' {s}/{per}\"");
                let read = f64::from(d) + f64::from(m) / 60.0 + f64::from(s) / (3600.0 * f64::from(parts));
                assert!((read - v.abs()).abs() <= 0.501 / (3600.0 * f64::from(parts)), "{v} read as {read}");
            }
        }
        assert_eq!(dms(10.999_999_99), [(11, 1), (0, 1), (0, 1000)]);
        assert_eq!(dms(f64::NAN), [(0, 1), (0, 1), (0, 1000)]);
        assert_eq!(dms(f64::INFINITY)[0], (u32::MAX, 1));
    }

    /// A block cut in every place, in both byte orders: no panic. Cut just after the main
    /// directory's entries, before its "next" offset: not written, neither when it points to a GPS
    /// directory, cut away (E.59), nor when a new main directory is needed.
    #[test]
    fn cut_blocks() {
        for little in [true, false] {
            let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
            let with_gps = crate::meta::write_exif(&[field(Tag::Make, ascii("Maker name")), field(Tag::GPSLatitudeRef, ascii("N"))], little).unwrap();
            let without = crate::meta::write_exif(&[field(Tag::Make, ascii("Maker name"))], little).unwrap();
            for t in [&with_gps, &without] {
                for cut in 0..t.len() {
                    let _ = placed(&t[..cut], ((1.0, 2.0), Some(3.0)));
                }
            }
            let entries_end = |t: &[u8]| {
                let n = |b: &[u8]| if little { u32::from_le_bytes(b.try_into().unwrap()) } else { u32::from_be_bytes(b.try_into().unwrap()) } as usize;
                let ifd = n(&t[4..8]);
                let count = if little { u16::from_le_bytes([t[ifd], t[ifd + 1]]) } else { u16::from_be_bytes([t[ifd], t[ifd + 1]]) } as usize;
                ifd + 2 + 12 * count
            };
            assert!(placed(&with_gps[..entries_end(&with_gps)], ((1.0, 2.0), None)).is_none(), "little {little}");
            assert!(placed(&without[..entries_end(&without)], ((1.0, 2.0), None)).is_none(), "little {little}");
            assert!(placed(&without[..entries_end(&without) + 4], ((1.0, 2.0), None)).is_some(), "little {little}");
        }
    }

    /// Audit N14.1: the camera's position is not left in the bytes of the copy, where no field leads
    /// to it: neither beside the sidecar's, nor when the place is left out. All made up, at sea.
    #[test]
    fn the_old_position_leaves_no_bytes() {
        use crate::encode::{Format, Options, Original};
        use crate::meta_strip::Keep;
        let r = |n, d| Rational { num: n, denom: d };
        let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
        let bytes_of = |v: &[u32], little: bool| v.iter().flat_map(|&n| binary::long(n, little)).collect::<Vec<u8>>();
        // Numbers that nothing else writes.
        let (lat, lon, height) = ([30, 1, 15, 1, 254_301, 10_007], [45, 1, 31, 1, 147_001, 10_007], [826_903, 10_007]);
        let pairs = |v: &[u32]| Value::Rational(v.chunks(2).map(|p| r(p[0], p[1])).collect());
        let fields = [
            field(Tag::Make, ascii("Made-up camera")),
            field(Tag::GPSLatitudeRef, ascii("N")),
            field(Tag::GPSLatitude, pairs(&lat)),
            field(Tag::GPSLongitudeRef, ascii("W")),
            field(Tag::GPSLongitude, pairs(&lon)),
            field(Tag::GPSAltitude, pairs(&height)),
            field(Tag::GPSImgDirection, Value::Rational(vec![r(312, 1)])),
        ];
        let holds = |file: &[u8], v: &[u32]| [true, false].iter().any(|&l| binary::find(file, &bytes_of(v, l)).is_some());
        for little in [true, false] {
            let t = crate::meta::write_exif(&fields, little).unwrap();
            assert!(holds(&t, &lat) && holds(&t, &lon) && holds(&t, &height));
            let out = placed(&t, ((12.345678, 67.875), Some(95.0))).unwrap();
            assert!(!holds(&out, &lat) && !holds(&out, &lon) && !holds(&out, &height), "little {little}");
            assert_eq!((get(&out, Tag::GPSImgDirection), get(&out, Tag::GPSAltitude)), (Some("312".into()), Some("95".into())), "what stays is still read");
            // Without an altitude in the sidecar the camera's stays, read from where it was.
            let out = placed(&t, ((12.345678, 67.875), None)).unwrap();
            assert!(!holds(&out, &lat) && !holds(&out, &lon) && holds(&out, &height));
            assert_eq!(get(&out, Tag::GPSAltitude), get(&t, Tag::GPSAltitude));
        }
        let image = image::DynamicImage::new_rgb8(8, 6);
        let exif = crate::meta::write_exif(&fields, true);
        let jpeg = Original::with_exif(image.clone(), exif).encode(&Options::default()).unwrap();
        assert!(holds(&jpeg, &lat));
        let sidecar = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E"/></rdf:RDF></x:xmpmeta>"#;
        let original = Original::with_meta_beside(image, &jpeg, "a.jpg", Some(sidecar));
        for format in [Format::Jpeg, Format::Png, Format::Webp] {
            for meta in [Keep::All, Keep::NoPlace] {
                let out = original.encode(&Options { format, meta, ..Options::default() }).unwrap();
                assert!(!holds(&out, &lat) && !holds(&out, &lon), "{format:?}, {meta:?}");
            }
        }
    }

    /// Reading again after the audit 0.80.0, R34.1: a GPS directory that says more entries than the block
    /// holds cannot be read nor blanked, and neither can one past its end (E.59). No new one is written,
    /// which made the block good again with the camera's position still in its bytes: without the place it
    /// is left out whole, whatever the file it comes from. All made up, at sea.
    #[test]
    fn a_ruined_gps_directory_is_not_written_beside() {
        use crate::encode::{Format, Options, Original};
        use crate::meta_strip::Keep;
        let r = |n, d| Rational { num: n, denom: d };
        let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
        // Seconds that nothing else writes.
        let fields = [
            field(Tag::GPSLatitudeRef, ascii("N")),
            field(Tag::GPSLatitude, Value::Rational(vec![r(30, 1), r(15, 1), r(254_301, 10_007)])),
            field(Tag::GPSLongitudeRef, ascii("W")),
            field(Tag::GPSLongitude, Value::Rational(vec![r(45, 1), r(31, 1), r(147_001, 10_007)])),
        ];
        let holds = |file: &[u8]| [254_301, 147_001].iter().any(|&n| [true, false].iter().any(|&l| binary::find(file, &binary::long(n, l)).is_some()));
        let sidecar = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E"/></rdf:RDF></x:xmpmeta>"#;
        for (little, past) in [(true, None), (false, None), (true, Some(0)), (false, Some(0)), (true, Some(1 << 20)), (false, Some(1 << 20))] {
            let mut t = crate::meta::write_exif(&fields, little).unwrap();
            let ifd0 = binary::u32_at(&t, 4, little).unwrap() as usize;
            let entries = binary::u16_at(&t, ifd0, little).unwrap() as usize;
            let pointer = (0..entries).map(|i| ifd0 + 2 + 12 * i).find(|&at| binary::u16_at(&t, at, little) == Some(GPS_POINTER)).unwrap();
            let gps = binary::u32_at(&t, pointer + 8, little).unwrap() as usize;
            if let Some(past) = past {
                let at = t.len() as u32 + past;
                t[pointer + 8..pointer + 12].copy_from_slice(&binary::long(at, little));
            } else {
                let many = ((t.len() - gps) / 12 + 1) as u16;
                t[gps..gps + 2].copy_from_slice(&if little { many.to_le_bytes() } else { many.to_be_bytes() });
            }
            assert!(holds(&t));
            let image = image::DynamicImage::new_rgb8(8, 6);
            for from in [Format::Jpeg, Format::Png, Format::Webp] {
                let file = Original::with_exif(image.clone(), Some(t.clone())).encode(&Options { format: from, ..Options::default() }).unwrap();
                assert!(holds(&file));
                for sidecar in [None, Some(&sidecar[..])] {
                    let original = Original::with_meta_beside(image.clone(), &file, &format!("a.{}", from.ext()), sidecar);
                    for format in [Format::Jpeg, Format::Png, Format::Webp, Format::Tiff] {
                        let out = original.encode(&Options { format, meta: Keep::NoPlace, ..Options::default() }).unwrap();
                        assert!(!holds(&out), "{from:?} to {format:?}, little {little}, past the end {past:?}, sidecar {}", sidecar.is_some());
                    }
                }
            }
            assert_eq!(placed(&t, ((12.345678, 67.875), None)), None, "little {little}, past the end {past:?}");
        }
    }
}
