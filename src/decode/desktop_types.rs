//! The types of `assets/eyecansee.desktop` (`MimeType=`) against the formats EyeCanSee opens
//! (audit 7.11): on Linux a file manager offers EyeCanSee in "Open with" only for the types
//! listed there. Test only.

use std::collections::BTreeSet;

/// For each extension EyeCanSee opens, the types the `.desktop` lists for it: its own
/// type in shared-mime-info (2.5.1, Fedora 45), with an older name kept where the `.desktop`
/// has it too. Empty: shared-mime-info has no type for the extension, so there is nothing to
/// list. A type that is only a parent (`image/x-dcraw`) is not enough: GNOME then shows the
/// app among the registered ones, not the recommended ones (`gio mime image/x-canon-crw`).
const TYPES: &[(&str, &[&str])] = &[
    // `image` and its names (`image_alias`).
    ("png", &["image/png"]),
    ("apng", &["image/apng"]),
    ("jpg", &["image/jpeg"]),
    ("jpeg", &["image/jpeg"]),
    ("jfif", &["image/jpeg"]),
    ("jpe", &["image/jpeg"]),
    ("mpo", &[]),
    ("jps", &[]),
    ("gif", &["image/gif"]),
    ("webp", &["image/webp"]),
    ("pnm", &["image/x-portable-anymap"]),
    ("pbm", &["image/x-portable-bitmap"]),
    ("pgm", &["image/x-portable-graymap"]),
    ("ppm", &["image/x-portable-pixmap"]),
    ("pam", &[]),
    ("tif", &["image/tiff"]),
    ("tiff", &["image/tiff"]),
    ("tga", &["image/x-tga"]),
    ("bmp", &["image/bmp"]),
    ("ico", &["image/vnd.microsoft.icon"]),
    ("cur", &["image/x-win-bitmap"]),
    ("hdr", &["image/vnd.radiance"]),
    ("exr", &["image/x-exr"]),
    ("ff", &["image/x-farbfeld"]),
    ("qoi", &["image/qoi"]),
    // HEIF (`image/heic` is the older name), JPEG XL, SVG.
    ("heic", &["image/heif", "image/heic"]),
    ("heif", &["image/heif"]),
    ("hif", &["image/heif"]),
    ("avif", &["image/avif"]),
    ("jxl", &["image/jxl"]),
    ("svg", &["image/svg+xml"]),
    ("svgz", &["image/svg+xml-compressed"]),
    // `EXTRA` (`image/x-dds` is the older name of DDS).
    ("psd", &["image/vnd.adobe.photoshop"]),
    ("ora", &["image/openraster"]),
    ("pcx", &["image/vnd.zbrush.pcx"]),
    ("sgi", &["image/x-sgi"]),
    ("rgb", &["image/x-rgb"]),
    ("rgba", &[]),
    ("bw", &[]),
    ("wbmp", &["image/vnd.wap.wbmp"]),
    ("xbm", &["image/x-xbitmap"]),
    ("xpm", &["image/x-xpixmap"]),
    ("otb", &[]),
    ("dds", &["image/vnd.ms-dds", "image/x-dds"]),
    ("icns", &["image/x-icns"]),
    ("jp2", &["image/jp2"]),
    ("j2k", &["image/x-jp2-codestream"]),
    ("j2c", &["image/x-jp2-codestream"]),
    ("jpf", &["image/jpx"]),
    ("jpx", &["image/jpx"]),
    // `MAGICK`.
    ("psb", &[]),
    ("xcf", &["image/x-xcf"]),
    ("ras", &["image/x-cmu-raster"]),
    ("sun", &["image/x-sun-raster"]),
    ("pict", &["image/x-pict"]),
    ("pct", &["image/x-pict"]),
    ("miff", &[]),
    ("mng", &["video/x-mng"]),
    ("jng", &["image/x-jng"]),
    ("dpx", &[]),
    ("cin", &[]),
    ("fits", &["application/fits"]),
    ("xwd", &["image/x-xwindowdump"]),
    ("pfm", &["image/x-pfm"]),
    ("pgx", &[]),
    ("wpg", &["application/x-wpg"]),
    ("viff", &[]),
    ("vicar", &[]),
    // Cameras' RAW files (rawler, `SONY_RAW`).
    ("3fr", &["image/x-hasselblad-3fr"]),
    ("ari", &[]),
    ("arw", &["image/x-sony-arw"]),
    ("cr2", &["image/x-canon-cr2"]),
    ("cr3", &["image/x-canon-cr3"]),
    ("crm", &[]),
    ("crw", &["image/x-canon-crw"]),
    ("dcr", &["image/x-kodak-dcr"]),
    ("dcs", &[]),
    ("dng", &["image/x-adobe-dng"]),
    ("erf", &["image/x-epson-erf"]),
    ("fff", &["image/x-hasselblad-fff"]),
    ("iiq", &["image/x-phaseone-iiq"]),
    ("kdc", &["image/x-kodak-kdc"]),
    ("mef", &["image/x-mamiya-mef"]),
    ("mos", &["image/x-leaf-mos"]),
    ("mrw", &["image/x-minolta-mrw"]),
    ("nef", &["image/x-nikon-nef"]),
    ("nrw", &["image/x-nikon-nrw"]),
    ("orf", &["image/x-olympus-orf"]),
    ("ori", &[]),
    ("pef", &["image/x-pentax-pef"]),
    ("qtk", &[]),
    ("raf", &["image/x-fuji-raf"]),
    ("raw", &["image/x-panasonic-rw"]),
    ("rw2", &["image/x-panasonic-rw2"]),
    ("rwl", &["image/x-panasonic-rw2"]),
    ("sr2", &["image/x-sony-sr2"]),
    ("srf", &["image/x-sony-srf"]),
    ("srw", &["image/x-samsung-srw"]),
    ("x3f", &["image/x-sigma-x3f"]),
    // `VIDEO` (`video/x-matroska` and `video/x-msvideo`: the older names, aliases today).
    ("mp4", &["video/mp4"]),
    ("m4v", &["video/mp4"]),
    ("lrv", &["video/mp4"]),
    ("insv", &[]),
    ("mov", &["video/quicktime"]),
    ("mkv", &["video/x-matroska"]),
    ("webm", &["video/webm"]),
    ("avi", &["video/x-msvideo"]),
    ("wmv", &["video/x-ms-wmv"]),
    ("mpg", &["video/mpeg"]),
    ("mpeg", &["video/mpeg"]),
    ("mts", &["video/mp2t"]),
    ("m2ts", &["video/mp2t"]),
    ("3gp", &["video/3gpp"]),
    ("flv", &["video/x-flv"]),
    ("ogv", &["video/ogg"]),
    // 3D models (`MODEL`, `OCCT`). Collada and X3D: IANA's types, not in shared-mime-info 2.5.1.
    ("stl", &["model/stl"]),
    ("obj", &["model/obj"]),
    ("ply", &[]),
    ("glb", &["model/gltf-binary"]),
    ("gltf", &["model/gltf+json"]),
    ("3mf", &["model/3mf"]),
    ("ifc", &[]),
    ("fbx", &[]),
    ("3ds", &["image/x-3ds"]),
    ("off", &[]),
    ("amf", &["application/x-amf"]),
    ("dae", &["model/vnd.collada+xml"]),
    ("zae", &[]),
    ("wrl", &["model/vrml"]),
    ("wrz", &[]),
    ("x3d", &["model/x3d+xml"]),
    ("x3dv", &["model/x3d+vrml", "model/x3d-vrml"]),
    ("x3dz", &[]),
    ("x3dvz", &[]),
    ("step", &["model/step"]),
    ("stp", &["model/step"]),
    ("iges", &["model/iges"]),
    ("igs", &["model/iges"]),
    ("brep", &[]),
    ("brp", &[]),
    // CAD drawings (`CAD`).
    ("dxf", &["image/vnd.dxf"]),
    ("dwg", &["image/vnd.dwg"]),
    ("hpgl", &["application/vnd.hp-hpgl"]),
    ("plt", &[]),
    ("hpg", &[]),
    ("hgl", &[]),
];

/// Types listed for more than one extension's own type: every camera RAW is a sub-type of
/// `image/x-dcraw` in shared-mime-info, also those without a type of their own.
const PARENTS: &[&str] = &["image/x-dcraw"];

/// Not a file type: folders, opened in the grid.
const NOT_FILES: &[&str] = &["inode/directory"];

/// Every extension of the lists of the code, whatever this build reads. Audio files (`AUDIO`)
/// are left out: the `.desktop` offers EyeCanSee for pictures, videos, models and drawings (the
/// Windows installer too, `default_app.rs`).
pub(crate) fn listed() -> BTreeSet<String> {
    let image = image::ImageFormat::all().flat_map(|f| f.extensions_str().iter().copied());
    let raw = rawler::decoders::supported_extensions().iter().copied();
    // Names known only to `kind`, `image_alias` and `ImageFormat::from_extension`.
    let names = ["jxl", "jfif", "apng", "cur", "mpo", "jps", "jpe"];
    let code = super::HEIF.iter().chain(super::SVG).chain(super::EXTRA).chain(super::MAGICK).chain(super::SONY_RAW);
    let code = code.chain(super::VIDEO).chain(crate::model::MODEL).chain(crate::cad::CAD).chain(crate::occt::OCCT);
    code.copied().chain(image).chain(raw).chain(names).map(str::to_lowercase).collect()
}

/// The types of `MimeType=` in the `.desktop`.
fn declared() -> BTreeSet<&'static str> {
    let desktop = include_str!("../../assets/eyecansee.desktop");
    let line = desktop.lines().map(str::trim).find_map(|l| l.strip_prefix("MimeType=")).expect("MimeType= in eyecansee.desktop");
    line.split(';').map(str::trim).filter(|t| !t.is_empty()).collect()
}

/// Every format EyeCanSee opens (but audio) has its types in the `.desktop`, and the `.desktop`
/// lists no type that is not one of them.
#[test]
fn desktop_file_lists_every_format() {
    let declared = declared();
    let table: std::collections::BTreeMap<&str, &[&str]> = TYPES.iter().copied().collect();
    assert_eq!(table.len(), TYPES.len(), "an extension twice in TYPES");
    let listed = listed();
    let mut wrong = Vec::new();
    for e in listed.iter().filter(|e| crate::decode::is_media(&format!("x.{e}")) && !crate::decode::is_audio(&format!("x.{e}"))) {
        match table.get(e.as_str()) {
            None => wrong.push(format!("{e}: opened, not in TYPES (its type in shared-mime-info, or none)")),
            Some(types) => wrong.extend(types.iter().filter(|t| !declared.contains(*t)).map(|t| format!("{e}: {t} missing from MimeType"))),
        }
    }
    wrong.extend(table.keys().filter(|e| !listed.contains(**e)).map(|e| format!("{e}: in TYPES, in no list of the code")));
    let known: BTreeSet<&str> = TYPES.iter().flat_map(|(_, t)| t.iter().copied()).chain(PARENTS.iter().copied()).chain(NOT_FILES.iter().copied()).collect();
    wrong.extend(declared.iter().filter(|t| !known.contains(*t)).map(|t| format!("{t}: in MimeType, the type of no format EyeCanSee opens")));
    assert!(wrong.is_empty(), "eyecansee.desktop and the formats differ:\n{}", wrong.join("\n"));
}

/// The AppStream metainfo has no list of types of its own (MT): the metadata generator takes
/// them from the `MimeType=` of the `.desktop` named in `<launchable>`, but only when the
/// metainfo lists none; a `<mediatype>` list replaces all of them (`appstreamcli compose` 1.1.3
/// gave the five listed videos instead of the 103 types of the `.desktop`).
#[test]
fn metainfo_takes_its_types_from_the_desktop_file() {
    let metainfo = include_str!("../../assets/io.github.IoSonoPiero.EyeCanSee.metainfo.xml");
    assert!(!metainfo.contains("<mediatype") && !metainfo.contains("<mimetype"), "the metainfo lists types: they would replace those of eyecansee.desktop");
    assert!(metainfo.contains(r#"<launchable type="desktop-id">eyecansee.desktop</launchable>"#), "the metainfo does not name eyecansee.desktop");
}
