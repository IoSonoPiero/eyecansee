//! What an EXIF says, as the XMP that says the same (XMP specification part 2; CIPA DC-010 for
//! the `exifEX` fields): for a picture written where an EXIF has no place, the pages of a PDF
//! without loss (#22). The date with its fraction and time zone, camera, lens and shot, the
//! position, author, description, copyright and comment. Left out: the maker note, the thumbnail,
//! the tags XMP has no name for, and what describes the pixels of the original.

use exif::{Context, Exif, In, Rational, Tag, Value};

use super::{EMPTY, How, Kind, Prop, rewrite};
use crate::binary::find;

/// `xmp` (or a new packet) with the fields of `exif` it does not have, for `w` × `h` pixels. The
/// position goes in whole or not at all: never half of it beside one the XMP has. `xmp` as it was
/// when either one cannot be read.
pub fn with_exif(xmp: Option<&[u8]>, exif: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let mut props = crate::meta::lenient(|r| r.read_raw(exif.to_vec())).map(|e| props(&e)).unwrap_or_default();
    if xmp.is_some_and(|x| find(x, b"GPSLatitude").is_some() || find(x, b"GPSLongitude").is_some()) {
        props.retain(|p| !p.name.starts_with("GPS"));
    }
    if props.is_empty() {
        return xmp.map(<[u8]>::to_vec);
    }
    rewrite(xmp.unwrap_or(EMPTY.as_bytes()), w, h, &props, How::default()).or_else(|| xmp.map(<[u8]>::to_vec))
}

/// How the value of a tag is written.
#[derive(Clone, Copy)]
enum As {
    /// Text, numbers whole or as fractions ("1/250"): as the EXIF has them.
    Plain,
    /// The same, in an ordered list.
    List,
    /// Bytes that are digits: a version ("0232").
    Digits,
    /// One byte that is a number (FileSource, SceneType).
    Byte,
    /// A text after the name of its character set.
    Marked,
}

/// The tags whose field in XMP has their name or the one here. The others are in `props`.
const TAGS: &[(Tag, &str, &str, As)] = &[
    (Tag::Make, "tiff", "Make", As::Plain),
    (Tag::Model, "tiff", "Model", As::Plain),
    (Tag::Software, "xmp", "CreatorTool", As::Plain),
    (Tag::XResolution, "tiff", "XResolution", As::Plain),
    (Tag::YResolution, "tiff", "YResolution", As::Plain),
    (Tag::ResolutionUnit, "tiff", "ResolutionUnit", As::Plain),
    (RATING, "xmp", "Rating", As::Plain),
    (Tag::ExifVersion, "exif", "ExifVersion", As::Digits),
    (Tag::ColorSpace, "exif", "ColorSpace", As::Plain),
    (Tag::ExposureTime, "exif", "ExposureTime", As::Plain),
    (Tag::FNumber, "exif", "FNumber", As::Plain),
    (Tag::ExposureProgram, "exif", "ExposureProgram", As::Plain),
    (Tag::SpectralSensitivity, "exif", "SpectralSensitivity", As::Plain),
    // The name of the first readers, then that of EXIF 2.3.
    (Tag::PhotographicSensitivity, "exif", "ISOSpeedRatings", As::List),
    (Tag::PhotographicSensitivity, "exifEX", "PhotographicSensitivity", As::Plain),
    (Tag::SensitivityType, "exifEX", "SensitivityType", As::Plain),
    (Tag::StandardOutputSensitivity, "exifEX", "StandardOutputSensitivity", As::Plain),
    (Tag::RecommendedExposureIndex, "exifEX", "RecommendedExposureIndex", As::Plain),
    (Tag::ISOSpeed, "exifEX", "ISOSpeed", As::Plain),
    (Tag::ShutterSpeedValue, "exif", "ShutterSpeedValue", As::Plain),
    (Tag::ApertureValue, "exif", "ApertureValue", As::Plain),
    (Tag::BrightnessValue, "exif", "BrightnessValue", As::Plain),
    (Tag::ExposureBiasValue, "exif", "ExposureBiasValue", As::Plain),
    (Tag::MaxApertureValue, "exif", "MaxApertureValue", As::Plain),
    (Tag::SubjectDistance, "exif", "SubjectDistance", As::Plain),
    (Tag::MeteringMode, "exif", "MeteringMode", As::Plain),
    (Tag::LightSource, "exif", "LightSource", As::Plain),
    (Tag::FocalLength, "exif", "FocalLength", As::Plain),
    (Tag::FocalLengthIn35mmFilm, "exif", "FocalLengthIn35mmFilm", As::Plain),
    (Tag::FlashEnergy, "exif", "FlashEnergy", As::Plain),
    (Tag::ExposureIndex, "exif", "ExposureIndex", As::Plain),
    (Tag::SensingMethod, "exif", "SensingMethod", As::Plain),
    (Tag::FileSource, "exif", "FileSource", As::Byte),
    (Tag::SceneType, "exif", "SceneType", As::Byte),
    (Tag::CustomRendered, "exif", "CustomRendered", As::Plain),
    (Tag::ExposureMode, "exif", "ExposureMode", As::Plain),
    (Tag::WhiteBalance, "exif", "WhiteBalance", As::Plain),
    (Tag::DigitalZoomRatio, "exif", "DigitalZoomRatio", As::Plain),
    (Tag::SceneCaptureType, "exif", "SceneCaptureType", As::Plain),
    (Tag::GainControl, "exif", "GainControl", As::Plain),
    (Tag::Contrast, "exif", "Contrast", As::Plain),
    (Tag::Saturation, "exif", "Saturation", As::Plain),
    (Tag::Sharpness, "exif", "Sharpness", As::Plain),
    (Tag::SubjectDistanceRange, "exif", "SubjectDistanceRange", As::Plain),
    (Tag::ImageUniqueID, "exif", "ImageUniqueID", As::Plain),
    (Tag::CameraOwnerName, "exifEX", "CameraOwnerName", As::Plain),
    (Tag::BodySerialNumber, "exifEX", "BodySerialNumber", As::Plain),
    (Tag::LensSpecification, "exifEX", "LensSpecification", As::List),
    (Tag::LensMake, "exifEX", "LensMake", As::Plain),
    (Tag::LensModel, "exifEX", "LensModel", As::Plain),
    (Tag::LensSerialNumber, "exifEX", "LensSerialNumber", As::Plain),
    (Tag::GPSAltitude, "exif", "GPSAltitude", As::Plain),
    (Tag::GPSAltitudeRef, "exif", "GPSAltitudeRef", As::Plain),
    (Tag::GPSSatellites, "exif", "GPSSatellites", As::Plain),
    (Tag::GPSStatus, "exif", "GPSStatus", As::Plain),
    (Tag::GPSMeasureMode, "exif", "GPSMeasureMode", As::Plain),
    (Tag::GPSDOP, "exif", "GPSDOP", As::Plain),
    (Tag::GPSSpeedRef, "exif", "GPSSpeedRef", As::Plain),
    (Tag::GPSSpeed, "exif", "GPSSpeed", As::Plain),
    (Tag::GPSTrackRef, "exif", "GPSTrackRef", As::Plain),
    (Tag::GPSTrack, "exif", "GPSTrack", As::Plain),
    (Tag::GPSImgDirectionRef, "exif", "GPSImgDirectionRef", As::Plain),
    (Tag::GPSImgDirection, "exif", "GPSImgDirection", As::Plain),
    (Tag::GPSMapDatum, "exif", "GPSMapDatum", As::Plain),
    (Tag::GPSDestBearingRef, "exif", "GPSDestBearingRef", As::Plain),
    (Tag::GPSDestBearing, "exif", "GPSDestBearing", As::Plain),
    (Tag::GPSDestDistanceRef, "exif", "GPSDestDistanceRef", As::Plain),
    (Tag::GPSDestDistance, "exif", "GPSDestDistance", As::Plain),
    (Tag::GPSProcessingMethod, "exif", "GPSProcessingMethod", As::Marked),
    (Tag::GPSAreaInformation, "exif", "GPSAreaInformation", As::Marked),
    (Tag::GPSDifferential, "exif", "GPSDifferential", As::Plain),
    (Tag::GPSHPositioningError, "exif", "GPSHPositioningError", As::Plain),
];

/// The stars given to a photo, the title and the keywords as Windows writes them.
const RATING: Tag = Tag(Context::Tiff, 0x4746);
const XP_TITLE: Tag = Tag(Context::Tiff, 0x9C9B);
const XP_KEYWORDS: Tag = Tag(Context::Tiff, 0x9C9E);

fn props(e: &Exif) -> Vec<Prop> {
    let mut out: Vec<Prop> = TAGS.iter().filter_map(|&(tag, prefix, name, how)| Some(Prop { prefix, name, kind: if matches!(how, As::List) { Kind::Seq } else { Kind::Text }, values: values(value(e, tag)?, how, e.little_endian())? })).collect();
    let mut add = |prefix, name, kind, values: Vec<String>| {
        if !values.is_empty() {
            out.push(Prop { prefix, name, kind, values });
        }
    };
    let one = |v: Option<String>| v.into_iter().collect::<Vec<_>>();
    let taken = one(date(e, Tag::DateTimeOriginal, Tag::SubSecTimeOriginal, Tag::OffsetTimeOriginal));
    add("exif", "DateTimeOriginal", Kind::Text, taken.clone());
    // Where the guidelines of the Metadata Working Group put it (`mwg`), read by this program too.
    add("photoshop", "DateCreated", Kind::Text, taken);
    add("xmp", "CreateDate", Kind::Text, one(date(e, Tag::DateTimeDigitized, Tag::SubSecTimeDigitized, Tag::OffsetTimeDigitized)));
    add("xmp", "ModifyDate", Kind::Text, one(date(e, Tag::DateTime, Tag::SubSecTime, Tag::OffsetTime)));
    let text = |tag| value(e, tag).and_then(ascii);
    add("dc", "description", Kind::Alt, one(text(Tag::ImageDescription)));
    add("dc", "creator", Kind::Seq, text(Tag::Artist).map(|a| crate::mwg::split_artist(&a)).unwrap_or_default());
    add("dc", "rights", Kind::Alt, one(text(Tag::Copyright)));
    add("dc", "title", Kind::Alt, one(value(e, XP_TITLE).and_then(windows)));
    let keywords = value(e, XP_KEYWORDS).and_then(windows).unwrap_or_default();
    add("dc", "subject", Kind::Bag, keywords.split(';').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect());
    add("exif", "UserComment", Kind::Alt, one(value(e, Tag::UserComment).and_then(|v| marked(v, e.little_endian()))));
    if let Some(flash) = value(e, Tag::Flash).and_then(|v| v.get_uint(0)) {
        let yes = |bit: u32| if flash >> bit & 1 == 1 { "True" } else { "False" }.to_string();
        add("exif", "Flash", Kind::Parts(&["Fired", "Return", "Mode", "Function", "RedEyeMode"]), vec![yes(0), (flash >> 1 & 3).to_string(), (flash >> 3 & 3).to_string(), yes(5), yes(6)]);
    }
    let place = |of, side| coordinate(value(e, of)?, &text(side)?);
    // Both, or a point that is nowhere.
    if let (Some(lat), Some(lon)) = (place(Tag::GPSLatitude, Tag::GPSLatitudeRef), place(Tag::GPSLongitude, Tag::GPSLongitudeRef)) {
        add("exif", "GPSLatitude", Kind::Text, vec![lat]);
        add("exif", "GPSLongitude", Kind::Text, vec![lon]);
    }
    if let (Some(lat), Some(lon)) = (place(Tag::GPSDestLatitude, Tag::GPSDestLatitudeRef), place(Tag::GPSDestLongitude, Tag::GPSDestLongitudeRef)) {
        add("exif", "GPSDestLatitude", Kind::Text, vec![lat]);
        add("exif", "GPSDestLongitude", Kind::Text, vec![lon]);
    }
    add("exif", "GPSTimeStamp", Kind::Text, one(gps_time(e)));
    out
}

fn value(e: &Exif, tag: Tag) -> Option<&Value> {
    e.get_field(tag, In::PRIMARY).map(|f| &f.value)
}

fn values(v: &Value, how: As, little: bool) -> Option<Vec<String>> {
    let all = match (how, v) {
        (As::Digits, Value::Undefined(b, _)) => vec![String::from_utf8(b.clone()).ok().filter(|d| d.bytes().all(|c| c.is_ascii_digit()))?],
        (As::Byte, Value::Undefined(b, _)) => vec![b.first()?.to_string()],
        (As::Marked, v) => vec![marked(v, little)?],
        (_, Value::Ascii(_)) => vec![ascii(v)?],
        // The unknown end of the range of a lens is 0/0 (EXIF, LensSpecification).
        (As::List, Value::Rational(l)) => l.iter().map(|r| format!("{}/{}", r.num, r.denom)).collect(),
        (_, Value::Rational(l)) => l.iter().take(1).filter(|r| r.denom != 0).map(|r| format!("{}/{}", r.num, r.denom)).collect(),
        (_, Value::SRational(l)) => l.iter().take(1).filter(|r| r.denom != 0).map(|r| format!("{}/{}", r.num, r.denom)).collect(),
        (As::List, v) => v.iter_uint()?.map(|n| n.to_string()).collect(),
        (_, v) => vec![v.get_uint(0)?.to_string()],
    };
    Some(all).filter(|l| !l.is_empty())
}

/// The text of an ASCII value, its parts (the two copyrights) on a line each; `None` for one of
/// only spaces.
fn ascii(v: &Value) -> Option<String> {
    let Value::Ascii(parts) = v else { return None };
    Some(parts.iter().map(|p| crate::mwg::text(p)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")).filter(|t| !t.is_empty())
}

/// A text after eight bytes that name its character set: ASCII, or UNICODE in the byte order of
/// the EXIF (`little`) or of its own mark. No name: read as ASCII. JIS is not read.
fn marked(v: &Value, little: bool) -> Option<String> {
    let Value::Undefined(b, _) = v else { return ascii(v) };
    let (name, text) = b.split_at_checked(8)?;
    let text = match name {
        b"UNICODE\0" => utf16(text, little),
        b"ASCII\0\0\0" | &[0, 0, 0, 0, 0, 0, 0, 0] => crate::mwg::text(text),
        _ => return None,
    };
    Some(text).filter(|t| !t.is_empty())
}

/// The bytes of a text of Windows (XPTitle…): UTF-16, little endian.
fn windows(v: &Value) -> Option<String> {
    let Value::Byte(b) = v else { return None };
    Some(utf16(b, true)).filter(|t| !t.is_empty())
}

fn utf16(b: &[u8], little: bool) -> String {
    let (b, little) = match b {
        [0xFF, 0xFE, rest @ ..] => (rest, true),
        [0xFE, 0xFF, rest @ ..] => (rest, false),
        _ => (b, little),
    };
    let units = b.as_chunks::<2>().0.iter().map(|p| if little { u16::from_le_bytes(*p) } else { u16::from_be_bytes(*p) });
    char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>().trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string()
}

/// "2001:02:03 04:05:06" with its fraction and time zone, when they are there, as
/// "2001-02-03T04:05:06.78+01:00"; `None` for a date left empty or that is not one.
fn date(e: &Exif, of: Tag, fraction: Tag, zone: Tag) -> Option<String> {
    let text = |tag| value(e, tag).and_then(ascii);
    let day = text(of)?;
    let b = day.as_bytes();
    let shaped = b.len() == 19 && b.iter().enumerate().all(|(i, c)| match i {
        4 | 7 | 10 | 13 | 16 => matches!(c, b':' | b'-' | b' ' | b'T'),
        _ => c.is_ascii_digit(),
    });
    if !shaped || &day[5..7] == "00" || &day[8..10] == "00" {
        return None;
    }
    let mut out = format!("{}-{}-{}T{}:{}:{}", &day[..4], &day[5..7], &day[8..10], &day[11..13], &day[14..16], &day[17..19]);
    if let Some(f) = text(fraction).filter(|f| f.bytes().all(|c| c.is_ascii_digit())) {
        out += &format!(".{f}");
    }
    let is_zone = |z: &String| z == "Z" || matches!(z.as_bytes(), [b'+' | b'-', a, b, b':', c, d] if [a, b, c, d].iter().all(|c| c.is_ascii_digit()));
    Some(out + &text(zone).filter(is_zone).unwrap_or_default())
}

/// Degrees, minutes and seconds as XMP has them, "30,12.3456N": the minutes to a hundred millionth,
/// less than a millimetre on the ground.
fn coordinate(v: &Value, side: &str) -> Option<String> {
    const PART: u64 = 100_000_000;
    let Value::Rational(l) = v else { return None };
    let side = side.chars().next().map(|c| c.to_ascii_uppercase()).filter(|c| "NSEW".contains(*c))?;
    let of = |i: usize| l.get(i).map_or(Some(0.0), number);
    let minutes = l.first().and_then(number)? * 60.0 + of(1)? + of(2)? / 60.0;
    if minutes > 180.0 * 60.0 {
        return None;
    }
    let parts = (minutes * PART as f64).round() as u64;
    let (degrees, rest) = (parts / (60 * PART), parts % (60 * PART));
    let minutes = format!("{}.{:08}", rest / PART, rest % PART);
    let minutes = minutes.trim_end_matches('0').trim_end_matches('.');
    Some(format!("{degrees},{minutes}{}{side}", if minutes.contains('.') { "" } else { ".0" }))
}

fn number(r: &Rational) -> Option<f64> {
    (r.denom != 0).then(|| r.to_f64())
}

/// The time of the position, always UTC, with its date: XMP has one field for both.
fn gps_time(e: &Exif) -> Option<String> {
    let day = value(e, Tag::GPSDateStamp).and_then(ascii)?;
    let b = day.as_bytes();
    if b.len() != 10 || !b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { matches!(c, b':' | b'-') } else { c.is_ascii_digit() }) {
        return None;
    }
    let Value::Rational(t) = value(e, Tag::GPSTimeStamp)? else { return None };
    let [h, m, s] = t.as_slice() else { return None };
    let (h, m, s) = (number(h)?, number(m)?, number(s)?);
    if h >= 24.0 || m >= 60.0 || s >= 61.0 {
        return None;
    }
    let seconds = format!("{:02}.{:03}", s as u32, ((s.fract() * 1000.0) as u32).min(999));
    let seconds = seconds.strip_suffix(".000").unwrap_or(&seconds);
    Some(format!("{}-{}-{}T{:02}:{:02}:{seconds}Z", &day[..4], &day[5..7], &day[8..10], h as u32, m as u32))
}

#[cfg(test)]
mod tests;
