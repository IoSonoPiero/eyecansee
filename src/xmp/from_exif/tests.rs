use exif::Field;

use super::*;
use crate::xmp_fields;

/// An EXIF of these fields.
fn exif(fields: &[(Tag, Value)], little: bool) -> Vec<u8> {
    let fields: Vec<Field> = fields.iter().map(|(tag, value)| Field { tag: *tag, ifd_num: In::PRIMARY, value: value.clone() }).collect();
    crate::meta::write_exif(&fields, little).unwrap()
}

fn ascii(t: &str) -> Value {
    Value::Ascii(vec![t.as_bytes().to_vec()])
}

fn ratio(l: &[(u32, u32)]) -> Value {
    Value::Rational(l.iter().map(|r| Rational::from(*r)).collect())
}

fn utf16le(t: &str) -> Vec<u8> {
    t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A made-up photo: names that are nobody's, a point in the open sea.
fn photo() -> Vec<(Tag, Value)> {
    vec![
        (Tag::Make, ascii("MadeUpMaker")),
        (Tag::Model, ascii("MadeUpCamera <1> & co")),
        (Tag::Software, ascii("MadeUpSoftware 1.0")),
        (Tag::DateTime, ascii("2001:02:04 05:06:07")),
        (Tag::DateTimeOriginal, ascii("2001:02:03 04:05:06")),
        (Tag::SubSecTimeOriginal, ascii("78 ")),
        (Tag::OffsetTimeOriginal, ascii("+01:00")),
        (Tag::DateTimeDigitized, ascii("2001:02:03 04:05:07")),
        (Tag::ExposureTime, ratio(&[(1, 250)])),
        (Tag::FNumber, ratio(&[(28, 10)])),
        (Tag::PhotographicSensitivity, Value::Short(vec![400])),
        (Tag::ExposureBiasValue, Value::SRational(vec![(-1, 3).into()])),
        (Tag::FocalLength, ratio(&[(50, 1)])),
        (Tag::Flash, Value::Short(vec![0x59])),
        (Tag::FileSource, Value::Undefined(vec![3], 0)),
        (Tag::ExifVersion, Value::Undefined(b"0232".to_vec(), 0)),
        (Tag::LensModel, ascii("MadeUpLens 24-70")),
        (Tag::LensSpecification, ratio(&[(24, 1), (70, 1), (28, 10), (0, 0)])),
        (Tag::BodySerialNumber, ascii("NOT-A-SERIAL")),
        (Tag::ImageDescription, ascii("Sea à l'aube")),
        (Tag::Artist, ascii("Ann Nobody; Bob Nobody")),
        (Tag::Copyright, ascii("MadeUpRights")),
        (Tag::UserComment, Value::Undefined(b"ASCII\0\0\0MadeUpComment".to_vec(), 0)),
        (RATING, Value::Short(vec![4])),
        (XP_TITLE, Value::Byte(utf16le("MadeUpTitle"))),
        (XP_KEYWORDS, Value::Byte(utf16le("sea; made up;"))),
        (Tag::GPSLatitudeRef, ascii("S")),
        (Tag::GPSLatitude, ratio(&[(30, 1), (12, 1), (3456, 100)])),
        (Tag::GPSLongitudeRef, ascii("W")),
        (Tag::GPSLongitude, ratio(&[(40, 1), (30, 1), (0, 1)])),
        (Tag::GPSAltitudeRef, Value::Byte(vec![1])),
        (Tag::GPSAltitude, ratio(&[(25, 2)])),
        (Tag::GPSDateStamp, ascii("2001:02:03")),
        (Tag::GPSTimeStamp, ratio(&[(3, 1), (5, 1), (65, 10)])),
    ]
}

/// Every kind of field, in both byte orders, as the specification writes them; read back by the
/// panel's own reader, and well-formed.
#[test]
fn fields_of_an_exif() {
    for little in [true, false] {
        let xmp = String::from_utf8(with_exif(None, &exif(&photo(), little), 40, 30).unwrap()).unwrap();
        roxmltree::Document::parse(&xmp).unwrap();
        for wanted in [
            "<tiff:Make>MadeUpMaker</tiff:Make>",
            "<tiff:Model>MadeUpCamera &lt;1&gt; &amp; co</tiff:Model>",
            "<xmp:CreatorTool>MadeUpSoftware 1.0</xmp:CreatorTool>",
            "<xmp:ModifyDate>2001-02-04T05:06:07</xmp:ModifyDate>",
            "<exif:DateTimeOriginal>2001-02-03T04:05:06.78+01:00</exif:DateTimeOriginal>",
            "<xmp:CreateDate>2001-02-03T04:05:07</xmp:CreateDate>",
            "<exif:ExposureTime>1/250</exif:ExposureTime>",
            "<exif:FNumber>28/10</exif:FNumber>",
            "<exif:ISOSpeedRatings><rdf:Seq><rdf:li>400</rdf:li></rdf:Seq></exif:ISOSpeedRatings>",
            "<exifEX:PhotographicSensitivity>400</exifEX:PhotographicSensitivity>",
            "<exif:ExposureBiasValue>-1/3</exif:ExposureBiasValue>",
            "<exif:FileSource>3</exif:FileSource>",
            "<exif:ExifVersion>0232</exif:ExifVersion>",
            "<exif:Flash rdf:parseType=\"Resource\"><exif:Fired>True</exif:Fired><exif:Return>0</exif:Return><exif:Mode>3</exif:Mode><exif:Function>False</exif:Function><exif:RedEyeMode>True</exif:RedEyeMode></exif:Flash>",
            "<exifEX:LensModel>MadeUpLens 24-70</exifEX:LensModel>",
            "<exifEX:LensSpecification><rdf:Seq><rdf:li>24/1</rdf:li><rdf:li>70/1</rdf:li><rdf:li>28/10</rdf:li><rdf:li>0/0</rdf:li></rdf:Seq></exifEX:LensSpecification>",
            "<exifEX:BodySerialNumber>NOT-A-SERIAL</exifEX:BodySerialNumber>",
            "<exif:UserComment><rdf:Alt><rdf:li xml:lang=\"x-default\">MadeUpComment</rdf:li></rdf:Alt></exif:UserComment>",
            "<exif:GPSLatitude>30,12.576S</exif:GPSLatitude>",
            "<exif:GPSLongitude>40,30.0W</exif:GPSLongitude>",
            "<exif:GPSTimeStamp>2001-02-03T03:05:06.500Z</exif:GPSTimeStamp>",
        ] {
            assert!(xmp.contains(wanted), "no {wanted} in {xmp}");
        }
        let f = xmp_fields::read(xmp.as_bytes());
        assert_eq!((f.title.as_deref(), f.caption.as_deref(), f.rights.as_deref(), f.rating), (Some("MadeUpTitle"), Some("Sea à l'aube"), Some("MadeUpRights"), Some(4)));
        assert_eq!((f.creators, f.keywords), (vec!["Ann Nobody".to_string(), "Bob Nobody".into()], vec!["sea".to_string(), "made up".into()]));
        assert_eq!((f.taken.as_deref(), f.altitude), (Some("2001-02-03T04:05:06.78+01:00"), Some(-12.5)));
        let (lat, lon) = f.gps.unwrap();
        assert!((lat + 30.2096).abs() < 1e-9 && (lon + 40.5).abs() < 1e-9, "{lat} {lon}");
    }
}

/// What the XMP already says stays, and its position is never mixed with the EXIF's.
#[test]
fn what_the_xmp_has_stays() {
    let own = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:e="http://ns.adobe.com/exif/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Make="OwnMaker" e:GPSLatitude="1,2.0N"/></rdf:RDF></x:xmpmeta>"#;
    let xmp = String::from_utf8(with_exif(Some(own.as_bytes()), &exif(&photo(), true), 40, 30).unwrap()).unwrap();
    assert!(xmp.contains("OwnMaker") && !xmp.contains("MadeUpMaker") && xmp.contains("MadeUpCamera"), "{xmp}");
    assert!(xmp.contains("1,2.0N") && xmp.matches("GPS").count() == 1, "{xmp}");
    // Not well-formed, or no EXIF: the packet as it was.
    let kept = |xmp: &[u8], exif: &[u8]| with_exif(Some(xmp), exif, 40, 30).as_deref() == Some(xmp);
    assert!(kept(b"<x:xmpmeta", &exif(&photo(), true)) && kept(own.as_bytes(), b"no EXIF"));
    assert_eq!(with_exif(None, b"no EXIF", 40, 30), None);
}

/// Dates left empty, half positions and impossible numbers are not written.
#[test]
fn values_that_say_nothing() {
    let of = |fields: &[(Tag, Value)]| with_exif(None, &exif(fields, true), 40, 30).map(|x| String::from_utf8(x).unwrap()).unwrap_or_default();
    for day in ["0000:00:00 00:00:00", "    :  :     :  :  ", "2001:02:03", "2001-é2-03 04:05:06"] {
        assert_eq!(of(&[(Tag::DateTimeOriginal, ascii(day))]), "", "{day}");
    }
    let south = [(Tag::GPSLatitudeRef, ascii("S")), (Tag::GPSLatitude, ratio(&[(30, 1), (59, 1), (5999, 100)]))];
    assert_eq!(of(&south), "", "a latitude alone");
    let point = |lat: &[(u32, u32)]| of(&[south[0].clone(), (Tag::GPSLatitude, ratio(lat)), (Tag::GPSLongitudeRef, ascii("E")), (Tag::GPSLongitude, ratio(&[(1, 1), (0, 1), (0, 1)]))]);
    // Seconds that round to a whole minute, and that to a whole degree.
    assert!(point(&[(29, 1), (59, 1), (4_294_967_279, 71_582_788)]).contains(">30,0.0S<"));
    assert!(point(&[(30, 1), (5123, 100), (0, 1)]).contains(">30,51.23S<"), "minutes with their fraction");
    assert_eq!(point(&[(0, 0), (0, 0), (0, 0)]), "");
    assert_eq!(point(&[(500, 1), (0, 1), (0, 1)]), "");
    assert_eq!(of(&[(Tag::FNumber, ratio(&[(0, 0)])), (Tag::Model, ascii("   "))]), "");
    let comment = |b: &[u8]| of(&[(Tag::UserComment, Value::Undefined(b.to_vec(), 0))]);
    assert_eq!(comment(b"ASCII\0\0\0     \0\0"), "");
    assert_eq!(comment(b"short"), "");
    assert!(comment(&[b"UNICODE\0".to_vec(), utf16le("Zoë")].concat()).contains(">Zoë<"));
}

/// An EXIF cut or changed at any byte makes no panic.
#[test]
fn damaged_exif_never_panics() {
    crate::meta_write::tests::never_panics(&exif(&photo(), true), |b| {
        let _ = with_exif(None, b, 40, 30);
    });
}
