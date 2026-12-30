//! IFC building models (BIM: IFC 2x3, 4, 4.3) through `ifc-lite` (pure Rust, MPL-2.0): every
//! element with geometry (walls, slabs, windows, beams, pipes, roads…) as triangles in the colour
//! of its style or, without one, of its kind. Openings are cut out of walls by the library.

use crate::model::{Builder, Mesh};

/// Elements drawn see-through in the IFC (glass, spaces) above this opacity are kept, the
/// others left out: they would hide what is inside them.
const MIN_ALPHA: f32 = 0.2;

pub fn read(bytes: &[u8]) -> Result<Mesh, String> {
    if !bytes.starts_with(b"ISO-10303-21") {
        return Err("not an IFC file".into());
    }
    let result = geometry(bytes)?;
    let mut b = Builder::up_to(crate::model_limit::IFC);
    for m in result.meshes {
        if m.color[3] < MIN_ALPHA || m.ifc_type.eq_ignore_ascii_case("IfcSpace") {
            continue;
        }
        let pos = m.positions.as_chunks::<3>().0.to_vec();
        let tris = m.indices.as_chunks::<3>().0.iter().copied();
        let rgb = [m.color[0], m.color[1], m.color[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        b.add(pos, tris, |_| Some(rgb))?;
    }
    // Buildings keep Z up.
    b.finish(true)
}

/// The geometry of the elements, on threads with the stack the library asks for: it goes down
/// nested parts one inside the other, and on the usual threads a file made for it overflowed them.
fn geometry(bytes: &[u8]) -> Result<ifc_lite_processing::ProcessingResult, String> {
    let work = || {
        #[cfg(test)]
        tests::RAN_ON.lock().unwrap().push((bytes.len(), std::thread::current().name().unwrap_or_default().to_string()));
        ifc_lite_processing::process_geometry(bytes)
    };
    ifc_lite_processing::run_on_geometry_pool(work).map_err(|e| {
        log!("IFC: its threads not started: {e}");
        crate::model_limit::too_many(crate::model_limit::MEMORY, ifc_lite_processing::GEOMETRY_STACK_BYTES)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files read (their length) and the thread each was read on.
    pub(super) static RAN_ON: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());

    /// Audit 30/12, C30b.7: the library goes deep into nested parts on the threads that work for
    /// it, and says to be run on its own, of 256 MiB of stack: on the usual ones, of 2 MiB, a file
    /// nested enough ended EyeCanSee. An IFC without anything in it, of a length no other test has.
    #[test]
    fn read_on_the_threads_with_a_large_stack() {
        let ifc = format!("ISO-10303-21;\nHEADER;\nENDSEC;\n/*{}*/\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n", "made up ".repeat(131));
        assert!(read(ifc.as_bytes()).is_err());
        let ran = RAN_ON.lock().unwrap();
        let on: Vec<&str> = ran.iter().filter(|(len, _)| *len == ifc.len()).map(|(_, on)| on.as_str()).collect();
        assert!(on.len() == 1 && on[0].starts_with("ifc-lite-geometry-"), "read on {on:?}");
    }

    #[test]
    fn not_ifc_refused() {
        assert!(read(b"<?xml").is_err());
        assert!(read(b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n").is_err());
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// Every IFC of the collection read, a line each: triangles, points, colours, size and a hash of
    /// the triangles, to compare two versions of ifc-lite (L80, 21/12: 27 against 35). The
    /// collection: `notes/test-files` or `EYECANSEE_TEST_FILES`.
    /// `cargo test ifc_files_live -- --ignored --nocapture`
    #[test]
    #[ignore = "the private collection: notes/test-files or EYECANSEE_TEST_FILES"]
    fn ifc_files_live() {
        use std::hash::{Hash, Hasher};
        let files = std::env::var_os("EYECANSEE_TEST_FILES").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files"), std::path::PathBuf::from);
        let mut ifc: Vec<_> = ["cad/ifc", "online/3d/ifc"].iter().flat_map(|d| std::fs::read_dir(files.join(d)).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ifc"))).collect();
        ifc.sort();
        assert!(!ifc.is_empty(), "no IFC in {}", files.display());
        for path in ifc {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            match read(&std::fs::read(&path).unwrap()) {
                Ok(m) => {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    for t in &m.tris {
                        t.map(|i| m.pos[i as usize].map(f32::to_bits)).hash(&mut h);
                    }
                    let colours: std::collections::HashSet<_> = m.colors.iter().collect();
                    println!("IFC {name}: {} triangles, {} points, {} colours, radius {:.3}, hash {:016x}", m.tris.len(), m.pos.len(), colours.len(), m.radius, h.finish());
                }
                Err(e) => println!("IFC {name}: error {e}"),
            }
        }
    }
}
