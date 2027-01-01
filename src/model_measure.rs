//! Measures of a 3D model (#141): its overall size along X, Y and Z, its surface and, when it is
//! closed (every edge shared by two triangles) and its faces turn the same way, its volume; and
//! the point of the model under the pointer, for a distance between two points. In the file's units.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use crate::model::Mesh;
use crate::model_view::background::Background;

mod index;
pub(crate) use index::Finder;
#[cfg(test)]
pub(crate) use index::tests::hills;

/// The sizes of the models seen, each measured once in the background (`get`). Kept for the
/// model read, not for its path: a file saved again under the same name and read again is
/// measured again (audit 6.8). `Weak` keeps the model's place, not its points: no other model
/// can take that place while the sizes are kept, and they go when the model has gone.
#[derive(Default)]
pub(crate) struct Memo {
    /// By path, with the model they are of: `None` while being measured, `Some(None)` if
    /// measuring panicked (not measured again).
    by: HashMap<String, (Weak<Mesh>, Option<Option<Sizes>>)>,
    done: Background<Measured>,
}

/// Sizes measured in the background, `None` if measuring panicked: the path and the model they
/// are of.
type Measured = (String, Weak<Mesh>, Option<Sizes>);

impl Memo {
    /// The sizes of `mesh`, read from `path`: measured in a thread of their own the first time,
    /// `None` until then, or if they could not be measured (`measuring`); `wake` when they are
    /// ready.
    pub(crate) fn get(&mut self, path: &str, mesh: &Arc<Mesh>, wake: impl FnOnce() + Send + 'static) -> Option<Sizes> {
        for (p, of, s) in self.done.drain() {
            // A late result of a model read before under the same path is dropped.
            if let Some((was, sizes)) = self.by.get_mut(&p)
                && was.ptr_eq(&of)
            {
                *sizes = Some(s);
            }
        }
        if let Some((_, s)) = self.by.get(path).filter(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(mesh))) {
            return s.clone().flatten();
        }
        self.by.retain(|_, (of, _)| of.strong_count() > 0);
        self.by.insert(path.to_string(), (Arc::downgrade(mesh), None));
        let (path, of, mesh) = (path.to_string(), Arc::downgrade(mesh), mesh.clone());
        let lost = (path.clone(), of.clone(), None);
        // A panic while measuring: sizes that could not be measured, instead of being measured
        // until the app is closed.
        self.done.run_or("model-measure", lost, move || (path, of, Some(sizes(&mesh))), wake);
        None
    }

    /// The sizes of `mesh`, read from `path`, if they are measured already (`get`).
    pub(crate) fn known(&self, path: &str, mesh: &Arc<Mesh>) -> Option<Sizes> {
        self.by.get(path).filter(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(mesh))).and_then(|(_, s)| s.clone().flatten())
    }

    /// `mesh`, read from `path`, is being measured (`get`): not once its sizes are there, nor
    /// if measuring it panicked.
    pub(crate) fn measuring(&self, path: &str, mesh: &Arc<Mesh>) -> bool {
        self.by.get(path).filter(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(mesh))).is_some_and(|(_, s)| s.is_none())
    }
}

/// What is measured once for a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    /// Along X, Y and Z of the file.
    pub size: [f64; 3],
    pub surface: f64,
    /// `None` for a model that is not closed (`open_edges` edges have one triangle only), or
    /// whose faces do not all turn the same way (`flipped` edges between two faces turned
    /// differently): the sum with its sign would be wrong.
    pub volume: Option<f64>,
    pub open_edges: usize,
    pub flipped: usize,
}

/// Points closer than this share a corner, relative to the model's size: files repeat the corners
/// of each triangle (STL), with rounding.
const WELD: f64 = 1e-6;

pub fn sizes(mesh: &Mesh) -> Sizes {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    // Only the points of the triangles, as the camera and the section: a file may keep others
    // (OBJ lines and points, PLY points no face uses).
    for p in mesh.tris.iter().flatten().map(|&v| mesh.pos[v as usize]) {
        for k in 0..3 {
            lo[k] = lo[k].min(f64::from(p[k]));
            hi[k] = hi[k].max(f64::from(p[k]));
        }
    }
    let size = if mesh.tris.is_empty() { [0.0; 3] } else { [0, 1, 2].map(|k| hi[k] - lo[k]) };
    let step = size.iter().copied().fold(0.0, f64::max).max(f64::MIN_POSITIVE) * WELD;
    let first = lo.map(|v| (v / step).round() as i64);
    // Each corner by its welded place, counted from the lowest: no more than about 1 / WELD
    // steps along each axis, as `round` and the cast to `i64` keep the order.
    let mut ids: HashMap<[u32; 3], u32> = HashMap::new();
    let mut weld = |i: u32| {
        let p = mesh.pos[i as usize];
        let key = [0, 1, 2].map(|k| u32::try_from((f64::from(p[k]) / step).round() as i64 - first[k]).expect("within the model's box"));
        let n = ids.len() as u32;
        *ids.entry(key).or_insert(n)
    };
    let mut surface = 0.0;
    let mut signed = 0.0;
    // Each edge once for each triangle that has it, from its corner to the next (`edges`).
    let mut ways: Vec<u64> = Vec::with_capacity(mesh.tris.len() * 3);
    for t in &mesh.tris {
        let [a, b, c] = t.map(|i| mesh.pos[i as usize].map(f64::from));
        let (u, v) = (sub(b, a), sub(c, a));
        let n = cross(u, v);
        surface += dot(n, n).sqrt() / 2.0;
        signed += dot(a, cross(b, c)) / 6.0;
        let w = t.map(&mut weld);
        if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
            continue;
        }
        ways.extend([(w[0], w[1]), (w[1], w[2]), (w[2], w[0])].map(|(x, y)| u64::from(x) << 32 | u64::from(y)));
    }
    drop(ids);
    let (open_edges, flipped) = edges(&mut ways);
    let volume = (open_edges == 0 && flipped == 0 && !mesh.tris.is_empty()).then_some(signed.abs());
    Sizes { size, surface, volume, open_edges, flipped }
}

/// Of the edges in `ways` (each from a corner to the next, as `from << 32 | to`, once for each
/// triangle): those that have not two triangles, and those with two triangles that go along it
/// the same way (faces turned differently; two faces turned the same way go along it the other
/// way round). Sorted in place: half the memory of a map from the edge to its counts (R6N).
fn edges(ways: &mut [u64]) -> (usize, usize) {
    use rayon::slice::ParallelSliceMut;
    ways.par_sort_unstable();
    let count = |w: u64| ways.partition_point(|&k| k <= w) - ways.partition_point(|&k| k < w);
    let (mut open, mut flipped) = (0, 0);
    let mut i = 0;
    while i < ways.len() {
        let w = ways[i];
        let along = ways[i..].partition_point(|&k| k == w);
        i += along;
        let (from, to) = (w >> 32, w & u64::from(u32::MAX));
        let back = count(to << 32 | from);
        // The edge counted once, from its lower corner, or from the higher if none goes up.
        if from > to && back > 0 {
            continue;
        }
        let all = along + back;
        open += usize::from(all != 2);
        flipped += usize::from(all == 2 && along != back);
    }
    (open, flipped)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Where the ray from `origin` along `dir` (model coordinates) first meets the model. On all the
/// cores: it is looked for at every move of the pointer, and on one core it took 10 ms on 2
/// million triangles (audit 6.15 b).
pub fn hit(mesh: &Mesh, origin: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]> {
    use rayon::prelude::*;
    let (o, d) = (origin.map(f64::from), dir.map(f64::from));
    let best = mesh.tris.par_iter().filter_map(|t| along(mesh, t, o, d)).min_by(f64::total_cmp);
    best.map(|k| [0, 1, 2].map(|i| (o[i] + d[i] * k) as f32))
}

#[cfg(test)]
thread_local! {
    /// Tests only: the triangles `along` has looked at on this thread.
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How far along the ray from `o` along `d` it meets the triangle `t`, in front of `o`.
fn along(mesh: &Mesh, t: &[u32; 3], o: [f64; 3], d: [f64; 3]) -> Option<f64> {
    #[cfg(test)]
    LOOKED.with(|n| n.set(n.get() + 1));
    let [a, b, c] = t.map(|i| mesh.pos[i as usize].map(f64::from));
    // Möller–Trumbore, both faces.
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-18 {
        return None;
    }
    let s = sub(o, a);
    let u = dot(s, p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let k = dot(e2, q) / det;
    (k > 0.0).then_some(k)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A closed cube of side 2 written as an ASCII STL: each triangle with its own corners.
    fn cube(open: bool) -> Mesh {
        let c = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 2.0 } else { 0.0 });
        let faces = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        let mut stl = String::from("solid c\n");
        for f in faces.iter().take(if open { 5 } else { 6 }) {
            for t in [[f[0], f[1], f[2]], [f[0], f[2], f[3]]] {
                stl += "facet normal 0 0 0\nouter loop\n";
                for v in t {
                    let p: [f64; 3] = c(v);
                    stl += &format!("vertex {} {} {}\n", p[0], p[1], p[2]);
                }
                stl += "endloop\nendfacet\n";
            }
        }
        stl += "endsolid c\n";
        crate::model::parse(stl.as_bytes(), "c.stl").unwrap()
    }

    #[test]
    fn size_surface_and_volume() {
        let s = sizes(&cube(false));
        assert_eq!(s.size, [2.0, 2.0, 2.0]);
        assert!((s.surface - 24.0).abs() < 1e-6 && (s.volume.unwrap() - 8.0).abs() < 1e-6, "{s:?}");
        assert_eq!(s.open_edges, 0);
        // Without its top: no volume, and the four edges around the hole said.
        let open = sizes(&cube(true));
        assert!(open.volume.is_none() && open.open_edges == 4 && (open.surface - 20.0).abs() < 1e-6, "{open:?}");
        assert_eq!(cube(false).unit, None);
    }

    /// `memo.get` until the sizes are measured.
    fn measured(memo: &mut Memo, path: &str, mesh: &Arc<Mesh>) -> Sizes {
        let wait = crate::test_wait::Wait::within(60);
        loop {
            if let Some(s) = memo.get(path, mesh, || {}) {
                return s;
            }
            wait.check(|| "the sizes measured".into());
            std::thread::yield_now();
        }
    }

    /// Audit 6.8 (a): the file saved again under the same name and read again is measured
    /// again, and the sizes of the model before, if they come late, are not taken for it.
    #[test]
    fn audit_6_8_a_new_model_same_path() {
        let mut memo = Memo::default();
        let (small, large) = (Arc::new(cube(false)), Arc::new(crate::model::parse(b"v 0 0 0\nv 5 0 0\nv 0 5 0\nf 1 2 3\n", "c.obj").unwrap()));
        assert_eq!(measured(&mut memo, "d/c.stl", &small).size, [2.0; 3]);
        assert_eq!(measured(&mut memo, "d/c.stl", &large).size, [5.0, 5.0, 0.0]);
        // Read again while the model before is still being measured: its result, late, is not
        // taken for the one read now.
        let mut late = Memo::default();
        assert_eq!(late.get("d/c.stl", &small, || {}), None);
        assert_eq!(measured(&mut late, "d/c.stl", &large).size, [5.0, 5.0, 0.0]);
    }

    /// Audit 6.17 (BG): two models asked for before either is measured are both measured, each
    /// in a thread of its own, and their sizes are there when the interface is woken; asked
    /// again, they are not measured again.
    #[test]
    fn audit_6_17_sizes_of_two_models_in_the_background() {
        use std::sync::mpsc;
        let mut memo = Memo::default();
        let (small, large) = (Arc::new(cube(false)), Arc::new(crate::model::parse(b"v 0 0 0\nv 5 0 0\nv 0 5 0\nf 1 2 3\n", "c.obj").unwrap()));
        let (tx, rx) = mpsc::channel();
        for (path, mesh) in [("d/a.stl", &small), ("d/b.obj", &large)] {
            let tx = tx.clone();
            assert_eq!(memo.get(path, mesh, move || tx.send(()).unwrap()), None);
        }
        for _ in 0..2 {
            rx.recv_timeout(crate::test_wait::limit(60)).expect("woken when measured");
        }
        let again = |memo: &mut Memo, path: &str, mesh: &Arc<Mesh>| {
            let tx = tx.clone();
            memo.get(path, mesh, move || tx.send(()).unwrap()).map(|s| s.size)
        };
        assert_eq!(again(&mut memo, "d/a.stl", &small), Some([2.0; 3]));
        assert_eq!(again(&mut memo, "d/b.obj", &large), Some([5.0, 5.0, 0.0]));
        assert_eq!(memo.known("d/b.obj", &large).map(|s| s.size), Some([5.0, 5.0, 0.0]));
        // Nobody holds a waker any more: no thread was started to use one.
        drop(tx);
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Err(mpsc::RecvTimeoutError::Disconnected), "measured again");
    }

    /// Audit 6.17 (BG): measuring a model that panicked woke nobody, and Measure said it was
    /// measuring the model until the app was closed. Now the interface is woken, and the model
    /// is not measured again (no panic at every frame).
    #[test]
    fn audit_6_17_sizes_after_a_panic() {
        use std::sync::mpsc;
        let mut memo = Memo::default();
        // A corner past the points: `sizes` panics on it (a `Mesh` never has one, `model::Mesh`).
        let mut broken = cube(false);
        broken.tris.push([0, 1, u32::MAX]);
        let broken = Arc::new(broken);
        let (tx, rx) = mpsc::channel();
        let wake = |tx: &mpsc::Sender<()>| {
            let tx = tx.clone();
            move || tx.send(()).unwrap()
        };
        assert_eq!(memo.get("d/b.stl", &broken, wake(&tx)), None);
        assert!(memo.measuring("d/b.stl", &broken));
        rx.recv_timeout(crate::test_wait::limit(60)).expect("woken after the panic");
        assert_eq!(memo.get("d/b.stl", &broken, wake(&tx)), None);
        // What Measure says (`measure_model`): no longer "measuring the model".
        assert!(!memo.measuring("d/b.stl", &broken));
        assert_eq!(memo.known("d/b.stl", &broken), None);
        // Nobody holds a waker any more: no thread was started to use one.
        drop(tx);
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Err(mpsc::RecvTimeoutError::Disconnected), "measured again");
    }

    /// Audit 6.8 (b): a point that no triangle uses, far away, is not in the size.
    #[test]
    fn audit_6_8_b_points_not_used() {
        let ply = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n100 100 100\n3 0 1 2\n";
        let m = crate::model::parse(ply.as_bytes(), "t.ply").unwrap();
        assert_eq!(m.pos.len(), 4);
        assert_eq!(sizes(&m).size, [1.0, 1.0, 0.0]);
    }

    /// Audit 6.8 (c): a closed cube with one face turned the other way has no volume (the sum
    /// with its sign would give a wrong one), and the edges around that face are counted.
    #[test]
    fn audit_6_8_c_faces_turned_differently() {
        let mut m = cube(false);
        // The top (z = 2): turned, it takes its part of the volume away instead of adding it.
        for t in &mut m.tris[2..4] {
            t.swap(1, 2);
        }
        let s = sizes(&m);
        assert_eq!((s.open_edges, s.volume, s.flipped), (0, None, 4), "{s:?}");
        let whole = sizes(&cube(false));
        assert_eq!((whole.flipped, whole.volume.is_some()), (0, true));
    }

    /// Audit 6.15 (b): the point under the pointer on a model of 2 million triangles (a grid of
    /// 1000 × 1000 squares), looked for at every move of the pointer: ms for each. `--release`.
    #[test]
    #[ignore = "a measure: by name, in --release"]
    fn audit_6_15_b_hit_time() {
        use std::fmt::Write;
        let n = 1000;
        let mut obj = String::new();
        for y in 0..=n {
            for x in 0..=n {
                let _ = writeln!(obj, "v {x} {y} 0");
            }
        }
        for y in 0..n {
            for x in 0..n {
                let (a, c) = (y * (n + 1) + x + 1, (y + 1) * (n + 1) + x + 1);
                let _ = writeln!(obj, "f {a} {} {}\nf {a} {} {c}", a + 1, c + 1, c + 1);
            }
        }
        let m = crate::model::parse(obj.as_bytes(), "g.obj").unwrap();
        let rays = 50;
        let t = std::time::Instant::now();
        for k in 0..rays {
            assert!(hit(&m, [k as f32 * 10.0 + 0.3, 500.6, 10.0], [0.0, 0.0, -1.0]).is_some());
        }
        println!("{} triangles: {:.1} ms for each point", m.tris.len(), t.elapsed().as_secs_f64() * 1000.0 / f64::from(rays));
    }

    /// Audit 6.15 (b): on all the cores, the point found is the one found on one, ray by ray,
    /// with triangles one behind the other and touching.
    #[test]
    fn audit_6_15_b_hit_as_on_one_core() {
        let mut obj = String::new();
        for z in 0..20 {
            for x in 0..30 {
                for y in 0..30 {
                    let h = f64::from(z) * 0.5 + f64::from((x * 7 + y * 3) % 5) * 0.1;
                    obj += &format!("v {x} {y} {h}\nv {} {y} {h}\nv {x} {} {}\n", x + 1, y + 1, h + 0.05);
                }
            }
        }
        for i in 0..20 * 30 * 30 {
            obj += &format!("f {} {} {}\n", 3 * i + 1, 3 * i + 2, 3 * i + 3);
        }
        let m = crate::model::parse(obj.as_bytes(), "t.obj").unwrap();
        let one = |o: [f32; 3], d: [f32; 3]| {
            let (of, df) = (o.map(f64::from), d.map(f64::from));
            let mut best: Option<f64> = None;
            for t in &m.tris {
                if let Some(k) = along(&m, t, of, df)
                    && best.is_none_or(|b| k < b)
                {
                    best = Some(k);
                }
            }
            best.map(|k| [0, 1, 2].map(|i| (of[i] + df[i] * k) as f32))
        };
        let mut met = 0;
        for i in 0..400 {
            let (x, y) = ((i % 20) as f32 * 1.55 + 0.1, (i / 20) as f32 * 1.5 + 0.2);
            let (o, d) = ([x, y, 30.0], [0.01 * (i % 3) as f32, -0.01, -1.0]);
            let found = hit(&m, o, d);
            assert_eq!(found, one(o, d), "ray {i}");
            met += usize::from(found.is_some());
        }
        assert!(met > 100, "{met}");
    }

    /// `sizes` as it was before R6N (two `HashMap`s, about 110 bytes for each triangle): what
    /// the new one must still give, number for number.
    fn sizes_before(mesh: &Mesh) -> Sizes {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in mesh.tris.iter().flatten().map(|&v| mesh.pos[v as usize]) {
            for k in 0..3 {
                lo[k] = lo[k].min(f64::from(p[k]));
                hi[k] = hi[k].max(f64::from(p[k]));
            }
        }
        let size = if mesh.tris.is_empty() { [0.0; 3] } else { [0, 1, 2].map(|k| hi[k] - lo[k]) };
        let step = size.iter().copied().fold(0.0, f64::max).max(f64::MIN_POSITIVE) * WELD;
        let mut ids: HashMap<[i64; 3], u32> = HashMap::new();
        let corner: Vec<u32> = mesh
            .pos
            .iter()
            .map(|p| {
                let key = p.map(|v| (f64::from(v) / step).round() as i64);
                let n = ids.len() as u32;
                *ids.entry(key).or_insert(n)
            })
            .collect();
        let (mut surface, mut signed) = (0.0, 0.0);
        let mut edges: HashMap<(u32, u32), (i32, i32)> = HashMap::new();
        for t in &mesh.tris {
            let [a, b, c] = t.map(|i| mesh.pos[i as usize].map(f64::from));
            let n = cross(sub(b, a), sub(c, a));
            surface += dot(n, n).sqrt() / 2.0;
            signed += dot(a, cross(b, c)) / 6.0;
            let w = t.map(|i| corner[i as usize]);
            if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
                continue;
            }
            for (x, y) in [(w[0], w[1]), (w[1], w[2]), (w[2], w[0])] {
                let e = edges.entry((x.min(y), x.max(y))).or_insert((0, 0));
                *e = (e.0 + 1, e.1 + if x < y { 1 } else { -1 });
            }
        }
        let open_edges = edges.values().filter(|e| e.0 != 2).count();
        let flipped = edges.values().filter(|e| e.0 == 2 && e.1 != 0).count();
        let volume = (open_edges == 0 && flipped == 0 && !mesh.tris.is_empty()).then_some(signed.abs());
        Sizes { size, surface, volume, open_edges, flipped }
    }

    /// `m` as an STL has it: each triangle with its own three points, moved by less than the
    /// welding step when `noise` (the rounding of the files).
    fn unrolled(m: &Mesh, noise: f32) -> Mesh {
        let pos = m.tris.iter().enumerate().flat_map(|(t, tri)| tri.map(|v| m.pos[v as usize].map(|c| c + noise * ((t % 7) as f32 - 3.0) / 3.0))).collect();
        let mut b = crate::model::Builder::up_to(crate::model_limit::PLY_BINARY);
        b.add(pos, (0..m.tris.len() as u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]), |_| None).unwrap();
        b.finish(true).unwrap()
    }

    /// R6N: the sizes measured with less memory are those of before, on models closed, open,
    /// with faces turned, with an edge of three faces, with triangles without area, with points
    /// no triangle uses, far from 0, all in one point and empty.
    #[test]
    fn r6n_sizes_as_before() {
        let mut models = vec![cube(false), cube(true)];
        let mut turned = cube(false);
        turned.tris[2].swap(1, 2);
        models.push(turned);
        models.push(unrolled(&hills(40), 0.0));
        // Moved by up to 1e-6 on a model 40 wide: within the welding step (4e-5).
        models.push(unrolled(&hills(40), 1e-6));
        models.push(hills(40));
        // Far from 0, as a model in the coordinates of a map.
        let mut far = hills(40);
        far.pos.iter_mut().for_each(|p| *p = p.map(|c| c + 100_000.0));
        models.push(far);
        // An edge with three faces, a triangle without area, a point no triangle uses.
        let mut odd = cube(false);
        let n = odd.pos.len() as u32;
        odd.pos.extend([[1.0, 1.0, 5.0], [0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [-50.0, 7.0, 3.0]]);
        odd.tris.push([0, 1, n]);
        odd.tris.push([n + 1, n + 2, n + 1]);
        models.push(odd);
        // Every point in the same place, and no triangle at all.
        let mut one = hills(40);
        one.pos.iter_mut().for_each(|p| *p = [3.0, 3.0, 3.0]);
        models.push(one);
        let mut none = cube(false);
        none.tris.clear();
        models.push(none);
        for (i, m) in models.iter().enumerate() {
            assert_eq!(sizes(m), sizes_before(m), "model {i}");
        }
    }

    /// R6N: measuring a model as an STL has it (each triangle with its own points) took about 110
    /// bytes for each triangle at most (1.1 GB at 10 million), on top of the model.
    #[test]
    fn r6n_sizes_memory() {
        let m = unrolled(&hills(300), 0.0);
        let tris = m.tris.len();
        let (s, peak) = crate::test_alloc::peak(|| sizes(&m));
        assert_eq!(s.open_edges, 4 * 300);
        let each = peak as f64 / tris as f64;
        println!("{tris} triangles: {each:.1} bytes for each at most");
        assert!(each < 60.0, "{each:.1} bytes for each triangle");
    }

    /// R6N: memory and time of `sizes`, before and now, on models of 2 and 10 million triangles,
    /// with their points shared (PLY, OBJ) or each triangle with its own (STL). `--release`.
    #[test]
    #[ignore = "a measure: by name, in --release"]
    fn r6n_cost() {
        for n in [1000, 2236] {
            for stl in [false, true] {
                let m = if stl { unrolled(&hills(n), 0.0) } else { hills(n) };
                let tris = m.tris.len();
                for (f, name) in [(sizes_before as fn(&Mesh) -> Sizes, "before"), (sizes, "now")] {
                    let t = std::time::Instant::now();
                    let (_, peak) = crate::test_alloc::peak(|| f(&m));
                    println!("{tris} triangles{}, {name}: {:.2?}, {} MB at most ({:.1} bytes for each)", if stl { " as in an STL" } else { "" }, t.elapsed(), peak >> 20, peak as f64 / tris as f64);
                }
            }
        }
    }

    #[test]
    fn the_point_under_the_pointer() {
        let m = cube(false);
        // From above, down through the middle: the top face.
        assert_eq!(hit(&m, [1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), Some([1.0, 1.0, 2.0]));
        assert_eq!(hit(&m, [5.0, 5.0, 10.0], [0.0, 0.0, -1.0]), None);
        // The camera's ray through the middle of the picture meets the model, and the point found
        // goes back to the middle of the picture.
        let view = crate::render3d::View::default();
        let (o, d) = crate::render3d::ray(&m, &view, [800.0, 600.0], [400.0, 300.0]);
        let p = hit(&m, o, d).unwrap();
        let back = crate::render3d::to_screen(&m, &view, [800.0, 600.0], p).unwrap();
        assert!((back[0] - 400.0).abs() < 0.01 && (back[1] - 300.0).abs() < 0.01, "{back:?}");
    }
}
