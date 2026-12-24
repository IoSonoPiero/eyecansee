//! The parts of a STEP assembly that are in other files, with the real CAD engine (`#[ignore]`) in
//! `EYECANSEE_OCCT`: read from the folder of the file opened and from nowhere else
//! (`tools/occt/ecs_step_pieces.hpp`). With the name of a file outside of it, however it is
//! written and wherever in the file, the model opens without that part. To see that the engine does
//! not even look for it: `strace -f -e trace=file,network` around these tests.

use super::*;
use crate::test_folders::Scratch;
use std::path::PathBuf;

/// A STEP file made up for these tests, line by line, with the numbers of its entities.
struct Step {
    data: String,
    last: usize,
}

impl Step {
    fn new() -> Self {
        let mut s = Step { data: String::new(), last: 0 };
        // #1 to #7: the contexts and the units of all that follows.
        s.add("APPLICATION_CONTEXT('automotive design')");
        s.add("PRODUCT_CONTEXT('',#1,'mechanical')");
        s.add("PRODUCT_DEFINITION_CONTEXT('part definition',#1,'')");
        s.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
        s.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        s.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
        s.add("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#4,#5,#6))REPRESENTATION_CONTEXT('',''))");
        s
    }

    fn add(&mut self, entity: &str) -> usize {
        self.last += 1;
        self.data += &format!("#{}={entity};\n", self.last);
        self.last
    }

    /// A product, with its definition (given) drawn by `shape`, a representation.
    fn product(&mut self, name: &str, shape: usize) -> usize {
        let product = self.add(&format!("PRODUCT('{name}','{name}','',(#2))"));
        let version = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let definition = self.add(&format!("PRODUCT_DEFINITION('','',#{version},#3)"));
        let its_shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        self.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{its_shape},#{shape})"));
        definition
    }

    fn axes(&mut self) -> usize {
        let (o, z, x) = (self.add("CARTESIAN_POINT('',(0.,0.,0.))"), self.add("DIRECTION('',(0.,0.,1.))"), self.add("DIRECTION('',(1.,0.,0.))"));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }

    /// A flat face with `sides` sides: `sides` - 2 triangles, which tell it from the others.
    fn face(&mut self, sides: usize) {
        let at: Vec<[f64; 2]> = (0..sides).map(|k| (k as f64 / sides as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [c * 10.0, s * 10.0]).collect();
        let points: Vec<usize> = at.iter().map(|p| self.add(&format!("CARTESIAN_POINT('',({:.6},{:.6},0.))", p[0], p[1]))).collect();
        let corners: Vec<usize> = points.iter().map(|p| self.add(&format!("VERTEX_POINT('',#{p})"))).collect();
        let edges: Vec<String> = (0..sides)
            .map(|k| {
                let (a, b) = (at[k], at[(k + 1) % sides]);
                let along = self.add(&format!("DIRECTION('',({:.6},{:.6},0.))", b[0] - a[0], b[1] - a[1]));
                let step = self.add(&format!("VECTOR('',#{along},1.)"));
                let line = self.add(&format!("LINE('',#{},#{step})", points[k]));
                let edge = self.add(&format!("EDGE_CURVE('',#{},#{},#{line},.T.)", corners[k], corners[(k + 1) % sides]));
                format!("#{}", self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},.T.)")))
            })
            .collect();
        let edges = self.add(&format!("EDGE_LOOP('',({}))", edges.join(",")));
        let bound = self.add(&format!("FACE_OUTER_BOUND('',#{edges},.T.)"));
        let axes = self.axes();
        let plane = self.add(&format!("PLANE('',#{axes})"));
        let face = self.add(&format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"));
        let shell = self.add(&format!("OPEN_SHELL('',(#{face}))"));
        let model = self.add(&format!("SHELL_BASED_SURFACE_MODEL('',(#{shell}))"));
        let shape = self.add(&format!("MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{model},#{axes}),#7)"));
        self.product("made up face", shape);
    }

    /// An assembly of one part, which is in another file. Its name is in the four places it can
    /// be in: `[assigned id, source, document's id, document's name]`, written as in the file.
    fn assembly(&mut self, name: [&str; 4]) {
        let (axes, placed) = (self.axes(), self.axes());
        let (whole, part) = (self.add(&format!("SHAPE_REPRESENTATION('',(#{axes}),#7)")), self.add(&format!("SHAPE_REPRESENTATION('',(#{placed}),#7)")));
        let (whole_of, part_of) = (self.product("made up assembly", whole), self.product("made up part", part));
        let used = self.add(&format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#{whole_of},#{part_of},'')"));
        let its_shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
        let moved = self.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{placed},#{axes})"));
        let relation = self.add(&format!("(REPRESENTATION_RELATIONSHIP('','',#{part},#{whole})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{moved})SHAPE_REPRESENTATION_RELATIONSHIP())"));
        self.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{relation},#{its_shape})"));
        let kind = self.add("DOCUMENT_TYPE('geometry')");
        let document = self.add(&format!("DOCUMENT_FILE('{}','{}','',#{kind},'',$)", name[2], name[3]));
        self.add(&format!("DOCUMENT_REPRESENTATION_TYPE('digital',#{document})"));
        let role = self.add("OBJECT_ROLE('mandatory',$)");
        let reference = self.add(&format!("APPLIED_DOCUMENT_REFERENCE(#{document},'',(#{part_of}))"));
        self.add(&format!("ROLE_ASSOCIATION(#{role},#{reference})"));
        let (source, role) = (self.add(&format!("EXTERNAL_SOURCE(IDENTIFIER('{}'))", name[1])), self.add("IDENTIFICATION_ROLE('external document id and location',$)"));
        self.add(&format!("APPLIED_EXTERNAL_IDENTIFICATION_ASSIGNMENT('{}',#{role},#{source},(#{document}))", name[0]));
    }

    fn write(&self, to: &Path) {
        let head = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('made up for a test'),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n";
        std::fs::write(to, format!("{head}{}ENDSEC;\nEND-ISO-10303-21;\n", self.data)).unwrap();
    }
}

/// `path` as the text of a STEP file.
fn step_text(path: &Path) -> String {
    path.to_str().unwrap().replace('\\', "\\\\")
}

/// The files of a test: the assembly in `folder`, faces beside it and faces outside.
struct Files {
    dir: Scratch,
    engine: PathBuf,
    folder: PathBuf,
    model: PathBuf,
}

/// The triangles of a model, or why it was not read.
type Read = Result<usize, String>;

impl Files {
    /// `None` without `EYECANSEE_OCCT`.
    fn new(name: &str) -> Option<Self> {
        let engine = PathBuf::from(std::env::var_os("EYECANSEE_OCCT")?);
        let dir = Scratch::new(&format!("eyecansee-occt-engine-{name}"));
        let folder = dir.join("folder");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();
        let files = Files { engine, model: folder.join("model.stp"), folder, dir };
        // 2 and 3 triangles beside the model, 5 everywhere else; the model has 1 of its own.
        files.face("beside.stp", 4);
        files.face("perch\u{e9}.stp", 4);
        files.face("third.stp", 5);
        files.face("inner/inner.stp", 7);
        files.face("../other/outside.stp", 7);
        files.face("../other/beside.stp", 7);
        Some(files)
    }

    fn face(&self, name: &str, sides: usize) {
        let mut s = Step::new();
        s.face(sides);
        s.write(&self.folder.join(name));
    }

    /// The file outside of the folder, by its whole path.
    fn outside(&self) -> PathBuf {
        self.dir.join("other").join("outside.stp")
    }

    /// The assembly of `parts`, each with its name in the four places (`Step::assembly`), opened as
    /// `opened`.
    fn opened_as(&self, opened: &Path, parts: &[[&str; 4]]) -> Read {
        let mut s = Step::new();
        s.face(3);
        parts.iter().for_each(|part| s.assembly(*part));
        s.write(&self.model);
        read(&self.engine, opened, 0, Use::Viewer, Use::Viewer.wait()).map(|raw| raw.tris.len())
    }

    fn places(&self, name: [&str; 4]) -> Read {
        self.opened_as(&self.model, &[name])
    }

    fn parts(&self, names: &[&str]) -> Read {
        self.opened_as(&self.model, &names.iter().map(|n| [*n, "", *n, *n]).collect::<Vec<_>>())
    }
}

/// The parts beside the file opened: with the name in each of the places it can be in, with the
/// codes STEP writes the letters outside of ASCII in, and several of them.
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_beside_live() {
    let Some(f) = Files::new("parts-beside") else { return };
    for k in 0..4 {
        let mut name = [""; 4];
        name[k] = "beside.stp";
        assert_eq!(f.places(name), Ok(3), "{name:?}");
    }
    for name in ["beside.stp", "perch\u{e9}.stp", "perch\\X\\E9.stp", "perch\\X2\\00E9\\X0\\.stp", "\\X\\62eside.stp"] {
        assert_eq!(f.parts(&[name]), Ok(3), "{name}");
    }
    assert_eq!(f.parts(&["beside.stp", "third.stp", "perch\u{e9}.stp"]), Ok(1 + 2 + 3 + 2));
}

/// A path that as text stays in the folder of the file opened is the same as the name of its file, and
/// so is a whole path, wherever it says and whatever system it is of.
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_beside_by_path_live() {
    let Some(f) = Files::new("parts-by-path") else { return };
    let whole = step_text(&f.folder.join("beside.stp"));
    let slashes = f.folder.to_str().unwrap().replace('\\', "/");
    let mut taken = vec![
        whole.clone(),
        // The file with the same name in another folder is not the one read.
        step_text(&f.dir.join("other").join("beside.stp")),
        "/beside.stp".into(),
        "/made-up/beside.stp".into(),
        r"C:\\beside.stp".into(),
        r"C:\\made-up\\folder\\beside.stp".into(),
        "c:/made-up/folder/beside.stp".into(),
        r"C:\\made-up/folder\\beside.stp".into(),
        r"C:\\made-up\\..\\.\\folder\\beside.stp".into(),
        r"C:\\made-up\\perch\X\E9.stp".into(),
        r"\\\\made-up\\shared\\beside.stp".into(),
        r"\\\\made-up\\shared\\folder\\beside.stp".into(),
        format!("{slashes}/beside.stp"),
        format!("{slashes}/./beside.stp"),
        format!("{slashes}/inner/../beside.stp"),
        format!("{slashes}/../folder/beside.stp"),
        "./beside.stp".into(),
        "././beside.stp".into(),
        "inner/../beside.stp".into(),
        "inner/./deeper/../../beside.stp".into(),
        // A folder that is not there: it is only text.
        "made-up/../beside.stp".into(),
        "./perch\\X2\\00E9\\X0\\.stp".into(),
        r"\X\2E\X\2Fbeside.stp".into(),
        r"inner\X\2F..\X\2Fbeside.stp".into(),
    ];
    if cfg!(windows) {
        taken.extend([r".\\beside.stp", r"inner\\..\\beside.stp", r"inner/..\\beside.stp", "./BESIDE.STP"].map(String::from));
        taken.extend([whole.to_uppercase(), whole.to_lowercase()]);
    }
    for name in &taken {
        assert_eq!(f.parts(&[name]), Ok(3), "{name}");
        for k in 0..4 {
            let mut places = [""; 4];
            places[k] = name;
            assert_eq!(f.places(places), Ok(3), "{places:?}");
        }
    }
    // One file under several names, and different ones.
    assert_eq!(f.parts(&["beside.stp", "./beside.stp", &whole]), Ok(1 + 2 * 3));
    assert_eq!(f.parts(&["./beside.stp", "inner/../third.stp", "../other/outside.stp"]), Ok(1 + 2 + 3));
    // The system would go through the link, to the `beside.stp` of the other folder.
    #[cfg(unix)]
    {
        std::fs::create_dir(f.dir.join("other").join("deeper")).unwrap();
        std::os::unix::fs::symlink(f.dir.join("other").join("deeper"), f.folder.join("away")).unwrap();
        assert_eq!(f.parts(&["away/../beside.stp"]), Ok(3), "a link to a folder");
    }
}

/// Names of other files than those beside the one opened, or of none.
fn names_elsewhere(f: &Files) -> Vec<String> {
    let outside = step_text(&f.outside());
    let slashes = f.outside().to_str().unwrap().replace('\\', "/");
    let here = slashes.trim_start_matches('/');
    vec![
        outside.clone(),
        slashes.clone(),
        slashes.replace('/', "\\X\\2F"),
        slashes.replace('/', "\\X2\\002F\\X0\\"),
        slashes.replace('/', "\\X4\\0000002F\\X0\\"),
        "../other/outside.stp".into(),
        r"..\\other\\outside.stp".into(),
        r"..\X\2Fother\X\2Foutside.stp".into(),
        "./../other/outside.stp".into(),
        "inner/inner.stp".into(),
        r"inner\\inner.stp".into(),
        format!("//127.0.0.1/{here}"),
        r"\\\\127.0.0.1\\made-up\\a.stp".into(),
        format!(r"\\\\?\\{outside}"),
        r"C:\\made-up\\a.stp".into(),
        "C:a.stp".into(),
        "beside.stp:a".into(),
        format!("file://{slashes}"),
        "http://127.0.0.1/a.stp".into(),
        "missing.stp".into(),
        "inner".into(),
        ".".into(),
        "..".into(),
        "NUL".into(),
        "CON".into(),
        "COM1.stp".into(),
        "beside.stp.".into(),
        String::new(),
    ]
}

/// Paths that lead elsewhere, or that only seem to lead beside the file opened.
fn paths_elsewhere(f: &Files) -> Vec<String> {
    let folder = f.folder.to_str().unwrap().replace('\\', "/");
    let mut paths = vec![
        "./inner/inner.stp".into(),
        "inner/../inner/inner.stp".into(),
        "inner/../../other/outside.stp".into(),
        "inner/../../folder/beside.stp".into(),
        "../folder/beside.stp".into(),
        "folder/beside.stp".into(),
        format!("{folder}/inner/inner.stp"),
        format!("{folder}/../other/outside.stp"),
        format!("{folder}//beside.stp"),
        format!("{folder}/beside.stp/"),
        format!("//{}/beside.stp", folder.trim_start_matches('/')),
        format!("//127.0.0.1/{}/beside.stp", folder.trim_start_matches('/')),
        format!("file://{folder}/beside.stp"),
        format!(r"\\\\?\\{}", step_text(&f.folder.join("beside.stp"))),
        format!(r"\\\\.\\{}", step_text(&f.folder.join("beside.stp"))),
        "/made-up/missing.stp".into(),
        "/made-up/..".into(),
        "/../beside.stp".into(),
        r"/made-up\\beside.stp".into(),
        r"C:\\made-up\\missing.stp".into(),
        r"C:\\made-up\\inner".into(),
        r"C:\\made-up\\NUL".into(),
        r"C:\\made-up\\..".into(),
        r"C:\\..\\beside.stp".into(),
        r"C:\\made-up\\beside.stp.".into(),
        r"C:\\made-up\\beside.stp ".into(),
        r"C:\\made-up\\beside.stp\\".into(),
        r"C:\\made-up\\beside.stp:a".into(),
        r"C:\\made-up\\\\beside.stp".into(),
        r"C:made-up\\beside.stp".into(),
        r"CC:\\made-up\\beside.stp".into(),
        r"1:\\made-up\\beside.stp".into(),
        r"\\made-up\\beside.stp".into(),
        r"\\\\made-up\\beside.stp".into(),
        r"\\\\made-up\\shared\\missing.stp".into(),
        r"\\\\made-up\\shared\\..\\beside.stp".into(),
        r"\\\\?\\C:\\made-up\\beside.stp".into(),
        r"\\\\?\\UNC\\made-up\\shared\\beside.stp".into(),
        r"\\\\.\\made-up\\shared\\beside.stp".into(),
        r"\\??\\C:\\made-up\\beside.stp".into(),
        "//made-up/shared/beside.stp".into(),
        "http://127.0.0.1/beside.stp".into(),
        ".//beside.stp".into(),
        "./beside.stp/".into(),
        "./beside.stp/.".into(),
        "./beside.stp:a".into(),
        "./beside.stp::$DATA".into(),
        "./C:beside.stp".into(),
        "C:beside.stp".into(),
        "C:/../beside.stp".into(),
        "./missing.stp".into(),
        "./inner".into(),
        "inner/..".into(),
        "./".into(),
        "/".into(),
        "./NUL".into(),
        "NUL/../beside.stp".into(),
        "com1.txt/../beside.stp".into(),
        ".../../beside.stp".into(),
        "inner /../beside.stp".into(),
        "inner./../beside.stp".into(),
        ".. /beside.stp".into(),
        "%2e/beside.stp".into(),
        "inner/%2e%2e/beside.stp".into(),
        r"\X2\2024\X0\/beside.stp".into(),
        r"inner/\X2\2025\X0\/beside.stp".into(),
        r"inner\X2\2215\X0\..\X2\2215\X0\beside.stp".into(),
        r"inner\X2\FF0F\X0\..\X2\FF0F\X0\beside.stp".into(),
    ];
    if cfg!(not(windows)) {
        paths.extend([r".\\beside.stp", r"inner\\..\\beside.stp", r"./inner\\..\\beside.stp", "./BESIDE.STP"].map(String::from));
    }
    paths
}

/// Every other name is a part that is missing: the rest of the model opens.
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_outside_live() {
    let Some(f) = Files::new("parts-outside") else { return };
    let outside = step_text(&f.outside());
    let refused = [names_elsewhere(&f), paths_elsewhere(&f)].concat();
    for name in &refused {
        assert_eq!(f.parts(&[name]), Ok(1), "{name}");
        for k in 0..4 {
            let mut places = [""; 4];
            places[k] = name;
            assert_eq!(f.places(places), Ok(1), "{places:?}");
        }
    }
    // A bad name in one place, the good one in another; a bad part among good ones.
    assert_eq!(f.places([&outside, "", "beside.stp", ""]), Ok(3));
    assert_eq!(f.parts(&["beside.stp", &outside, "../other/outside.stp", "third.stp"]), Ok(1 + 2 + 3));
    // A link beside the model does not lead out of the folder.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.outside(), f.folder.join("link.stp")).unwrap();
        for name in ["link.stp", "./link.stp", "inner/../link.stp", r"C:\\made-up\\link.stp", &step_text(&f.folder.join("link.stp"))] {
            assert_eq!(f.parts(&[name]), Ok(1), "a link: {name}");
        }
    }
}

/// What is in other folders is not even opened, nor looked for there: neither the file with the very
/// path the assembly has, nor its folder, whether the part is found beside the file opened or not.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_elsewhere_not_opened_live() {
    use std::io::Read as _;
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    let Some(f) = Files::new("parts-not-opened") else { return };
    let other = f.dir.join("other");
    // SAFETY: no pointers; the descriptor, when there is one, is this `File`'s alone.
    let mut events = unsafe {
        let fd = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        assert!(fd >= 0);
        std::fs::File::from_raw_fd(fd)
    };
    for folder in [&other, &f.folder.join("inner")] {
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).unwrap();
        // SAFETY: `path` is a text ended by zero, alive during the call.
        let watched = unsafe { libc::inotify_add_watch(std::os::fd::AsRawFd::as_raw_fd(&events), path.as_ptr(), libc::IN_OPEN | libc::IN_ACCESS) };
        assert!(watched >= 0);
    }
    // The system has written what happened by the time the engine has answered.
    let mut opened = || match events.read(&mut [0; 4096]) {
        Ok(bytes) => bytes > 0,
        Err(e) => {
            assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock);
            false
        }
    };
    std::fs::read(other.join("beside.stp")).unwrap();
    assert!(opened(), "a file that is read is seen");
    assert_eq!(f.parts(&[&step_text(&other.join("beside.stp"))]), Ok(3));
    assert!(!opened(), "the file of the whole path");
    for name in [names_elsewhere(&f), paths_elsewhere(&f)].concat() {
        assert_eq!(f.places([&name; 4]), Ok(1), "{name}");
        assert!(!opened(), "{name}");
    }
}

/// The same for the parts of a part; one that has itself or the file opened among its own ends.
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_of_parts_live() {
    let Some(f) = Files::new("parts-of-parts") else { return };
    let middle = |part: &str| {
        let mut s = Step::new();
        s.face(6);
        s.assembly([part, "", part, ""]);
        s.write(&f.folder.join("middle.stp"));
        f.parts(&["middle.stp"])
    };
    let (with, without) = (middle("beside.stp"), middle("missing.stp"));
    println!("a part of a part: {with:?} with it, {without:?} without");
    assert!(with.is_ok() && without.is_ok() && with != without);
    for part in ["./beside.stp", "inner/../beside.stp", r"C:\\made-up\\beside.stp"] {
        assert_eq!(middle(part), with, "{part}");
    }
    for part in [step_text(&f.outside()).as_str(), "../other/outside.stp", "inner/inner.stp", "middle.stp", "model.stp", "./middle.stp", r"C:\\made-up\\model.stp"] {
        assert_eq!(middle(part), without, "{part}");
    }
}

/// On Windows, where Open CASCADE makes the paths of the parts in other ways: the file opened by a
/// long path and from a network folder, and a name in other letters.
#[cfg(windows)]
#[test]
#[ignore = "needs the CAD engine: EYECANSEE_OCCT"]
fn occt_engine_parts_windows_paths_live() {
    let Some(f) = Files::new("parts-paths") else { return };
    assert_eq!(f.parts(&["BESIDE.STP"]), Ok(3));
    let outside = step_text(&f.outside());
    let model = f.model.display().to_string();
    let long = PathBuf::from(format!(r"\\?\{model}"));
    // This computer's own disk, if it is shared.
    let shared = PathBuf::from(format!(r"\\localhost\{}", model.replacen(':', "$", 1)));
    f.face("model.stp", 3);
    for opened in [long, shared] {
        if !opened.is_file() {
            println!("not tried, it is not there: {}", opened.display());
            continue;
        }
        assert_eq!(f.opened_as(&opened, &[["beside.stp", "", "beside.stp", ""]]), Ok(3), "{}", opened.display());
        assert_eq!(f.opened_as(&opened, &[[&outside, "", &outside, ""]]), Ok(1), "{}", opened.display());
        assert_eq!(f.opened_as(&opened, &[["C:/made-up/beside.stp", "", r"\\\\made-up\\shared\\beside.stp", ""]]), Ok(3), "{}", opened.display());
        println!("tried: {}", opened.display());
    }
}
