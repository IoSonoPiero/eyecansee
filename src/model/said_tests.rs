//! What the user reads of a 3D model that does not open, in both languages (ERR3D): never the
//! English of the libraries nor ours, which go to the log. Every file here is made up.

use crate::i18n::I18n;

const DAMAGED: (&str, &str) = ("the file is damaged or cannot be read", "il file è rovinato o non si legge");
const NO_SURFACES: (&str, &str) = ("The model has no surfaces to show.", "Il modello non ha superfici da mostrare.");
const ENDLESS: (&str, &str) = ("The model has parts that run to infinity: EyeCanSee cannot show it.", "Il modello ha parti che vanno all'infinito: EyeCanSee non può mostrarlo.");
const VERSION: (&str, &str) = ("The file is in a version of its format that EyeCanSee cannot read.", "Il file è in una versione del formato che EyeCanSee non sa leggere.");

/// The model `bytes` named `name` does not open, and `words` say why wherever it is shown.
fn refused(name: &str, bytes: &[u8], words: (&str, &str)) {
    let e = crate::model::parse(bytes, name).map(|m| m.tris.len()).unwrap_err();
    said_everywhere(name, bytes, &e, words);
}

/// The error `e` of the file `name`, a model or a drawing of `bytes`, is said with `words` (en, it)
/// wherever it is shown: the viewer, the thumbnail (the same error), the end of a conversion, a
/// message window, the lists.
pub(crate) fn said_everywhere(name: &str, bytes: &[u8], e: &str, words: (&str, &str)) {
    let job = crate::batch::Job { format: Some(crate::encode::Format::Png), ..Default::default() };
    let (id, detail) = crate::batch::convert(bytes, name, &job).unwrap_err();
    for (lang, cannot, words) in [("en", "Cannot open", words.0), ("it", "Impossibile aprire", words.1)] {
        let i18n = I18n::new(lang);
        let shown = format!("{cannot} {name}\n{words}");
        assert_eq!(i18n.cannot_load(name, e), shown, "{name}, {lang}: {e:?}");
        assert_eq!(i18n.not_opened(name, e), (shown.clone(), None), "{name}, {lang}");
        assert_eq!(i18n.error(id, &detail), shown, "{name} converted, {lang}");
        let (id, detail) = e.split_once('\u{1}').unwrap();
        assert_eq!(crate::save_dialogs::plain(&i18n.error_md(id, detail)), words, "{name}, {lang}");
        let brief = i18n.brief_load(e).unwrap_or_else(|| panic!("{name}: no few words, {lang}"));
        assert!(!brief.contains("brief") && !brief.contains('\u{1}'), "{brief}");
    }
    assert_eq!(crate::grid::too_large_sign(e), None, "{name}: taken for one too large");
}

/// A binary STL of one triangle.
fn stl(points: [[f32; 3]; 3]) -> Vec<u8> {
    let mut b = vec![0u8; 84];
    b[80] = 1;
    b.extend([[0.0; 3]].iter().chain(&points).flatten().flat_map(|c| c.to_le_bytes()));
    b.extend([0, 0]);
    b
}

const FAR: [[f32; 3]; 3] = [[-3e38, 0.0, 0.0], [3e38, 0.0, 0.0], [0.0, 3e38, 0.0]];

#[test]
fn stl_not_opened() {
    refused("a.stl", b"", DAMAGED);
    refused("a.stl", b"solid made up\nfacet normal 0 0 1\nouter loop\nvertex 0 zero 0\n", DAMAGED);
    refused("a.stl", &stl([[0.0; 3]; 3])[..100], DAMAGED);
    refused("a.stl", &[0u8; 84], NO_SURFACES);
    refused("a.stl", b"solid made up\nendsolid made up\n", NO_SURFACES);
    refused("a.stl", &stl([[f32::NAN; 3]; 3]), NO_SURFACES);
    refused("a.stl", &stl(FAR), ENDLESS);
    refused("a.stl", b"solid made up\nfacet normal 0 0 1\nouter loop\nvertex -3e38 0 0\nvertex 3e38 0 0\nvertex 0 3e38 0\nendloop\nendfacet\nendsolid made up\n", ENDLESS);
}

#[test]
fn obj_not_opened() {
    refused("a.obj", b"", NO_SURFACES);
    refused("a.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\n", NO_SURFACES);
    refused("a.obj", b"v 0 zero 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n", DAMAGED);
    refused("a.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n", DAMAGED);
    refused("a.obj", b"v -3e38 0 0\nv 3e38 0 0\nv 0 3e38 0\nf 1 2 3\n", ENDLESS);
}

/// In text and binary, a cloud of points too, and a header only the parser reads.
#[test]
fn ply_not_opened() {
    let ply = |format: &str, points: usize, faces: usize| format!("ply\nformat {format} 1.0\nelement vertex {points}\nproperty float x\nproperty float y\nproperty float z\nelement face {faces}\nproperty list uchar int vertex_indices\nend_header\n");
    let binary = |points: &[[f32; 3]], face: bool| {
        let mut b = ply("binary_little_endian", points.len(), face as usize).into_bytes();
        b.extend(points.iter().flatten().flat_map(|c| c.to_le_bytes()));
        if face {
            b.push(3);
            b.extend([0i32, 1, 2].iter().flat_map(|i| i.to_le_bytes()));
        }
        b
    };
    refused("a.ply", b"", DAMAGED);
    refused("a.ply", b"made up, not a model\n", DAMAGED);
    refused("a.ply", (ply("ascii", 3, 1) + "0 0 0\n1 zero 0\n0 1 0\n3 0 1 2\n").as_bytes(), DAMAGED);
    refused("a.ply", &binary(&FAR, true)[..200], DAMAGED);
    refused("a.ply", ply("ascii", 0, 0).as_bytes(), NO_SURFACES);
    refused("a.ply", &binary(&[], false), NO_SURFACES);
    for format in ["ascii", "binary_little_endian"] {
        refused("a.ply", format!("ply\nformat {format} 1.0\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n").as_bytes(), NO_SURFACES);
    }
    let far = "-3e38 0 0\n3e38 0 0\n0 3e38 0\n";
    refused("a.ply", (ply("ascii", 3, 1) + far + "3 0 1 2\n").as_bytes(), ENDLESS);
    refused("a.ply", (ply("ascii", 3, 0) + far).as_bytes(), ENDLESS);
    refused("a.ply", &binary(&FAR, true), ENDLESS);
    refused("a.ply", &binary(&FAR, false), ENDLESS);
}

/// The other formats of `MODEL` go the same way (`parse_with`): empty and made up. An empty
/// glTF or GLB has a sentence of its own (`model_gltf::CUT`).
#[test]
fn the_other_formats_not_opened() {
    for ext in crate::model::MODEL.iter().filter(|e| !["stl", "obj", "ply", "glb", "gltf"].contains(e)) {
        for bytes in [&b""[..], b"made up, not a model\n"] {
            // Nothing in a VRML or an X3D is a scene without anything.
            let words = if bytes.is_empty() && (ext.starts_with("x3d") || ext.starts_with("wr")) { NO_SURFACES } else { DAMAGED };
            refused(&format!("a.{ext}"), bytes, words);
        }
    }
    refused("a.gltf", b"made up, not a model\n", DAMAGED);
    refused("a.off", b"OFF\n3 1 0\n-3e38 0 0\n3e38 0 0\n0 3e38 0\n3 0 1 2\n", ENDLESS);
    refused("a.off", b"OFF\n3 0 0\n0 0 0\n1 0 0\n0 1 0\n", NO_SURFACES);
    refused("a.ifc", b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n", NO_SURFACES);
}

/// A version of the format left out is said as such: the file is not damaged.
#[test]
fn an_old_version_not_opened() {
    refused("a.wrl", b"#VRML V1.0 ascii\nSeparator { Cube { } }\n", VERSION);
    refused("a.off", b"4OFF\n1 0 0\n0 0 0 0\n", VERSION);
    refused("a.off", b"OFF BINARY\n", VERSION);
    refused("a.gltf", br#"{"asset":{"version":"1.0"},"scenes":{"made_up":{"nodes":[]}},"nodes":{}}"#, VERSION);
}
