//! The point of a model under the pointer for Measure (`super::hit`), kept for the model shown:
//! on a large model through an index of its triangles (audit 6.15 b, R6), made in a thread of
//! its own while Measure is on, about 10 bytes for each triangle; until it is ready, and on small
//! models, every triangle is looked at as before. The point found is the same either way.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use crate::model::Mesh;

/// Below this many triangles all of them are looked at (`super::hit`): an index would not be
/// faster to be worth its thread.
const INDEX_FROM: usize = 50_000;
/// Triangles in each leaf of the index.
const LEAF: usize = 8;
/// How much larger the boxes of the index are looked at than they are, relative to the model's
/// size: a triangle met just at its edge is not missed because of rounding.
const SLACK: f64 = 1e-4;

/// Finds the point under the pointer on the model measured.
#[derive(Default)]
pub(crate) struct Finder {
    /// The model the index is for (known by its place, as `Memo`), the index once made, and
    /// whether its making is still wanted.
    of: Option<(Weak<Mesh>, Arc<OnceLock<Index>>, Wanted)>,
}

/// Whether the making of an index is still wanted (`Finder::forget`).
type Wanted = Arc<AtomicBool>;

impl Finder {
    /// Where the ray from `origin` along `dir` (model coordinates) first meets `mesh`: as `hit`.
    pub(crate) fn hit(&mut self, mesh: &Arc<Mesh>, origin: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]> {
        match self.index(mesh) {
            Some(index) => index.hit(mesh, origin, dir),
            None => super::hit(mesh, origin, dir),
        }
    }

    /// The index of `mesh` started, if it is not made or being made: Measure is on over it.
    pub(crate) fn prepare(&mut self, mesh: &Arc<Mesh>) {
        self.index(mesh);
    }

    /// Whether the index of `mesh` is ready; its making started the first time.
    pub(crate) fn ready(&mut self, mesh: &Arc<Mesh>) -> bool {
        self.index(mesh).is_some()
    }

    /// The index of `mesh` if it is ready; its making started the first time.
    fn index(&mut self, mesh: &Arc<Mesh>) -> Option<&Index> {
        if mesh.tris.len() < INDEX_FROM {
            self.forget();
            return None;
        }
        if !self.of.as_ref().is_some_and(|(of, ..)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(mesh))) {
            self.forget();
            let (ready, wanted) = (Arc::new(OnceLock::new()), Arc::new(AtomicBool::new(true)));
            let (to, still, mesh_of) = (ready.clone(), wanted.clone(), mesh.clone());
            crate::logging::spawn_named("model-index", move || {
                if let Some(index) = Index::made(&mesh_of, &still) {
                    let _ = to.set(index);
                }
            });
            self.of = Some((Arc::downgrade(mesh), ready, wanted));
        }
        self.of.as_ref().and_then(|(_, ready, _)| ready.get())
    }

    /// The index goes (Measure off): one still being made stops.
    pub(crate) fn forget(&mut self) {
        if let Some((_, _, wanted)) = self.of.take() {
            wanted.store(false, Ordering::Relaxed);
        }
    }
}

/// A box of the index: the triangles under it are within it.
#[derive(Clone, Copy)]
struct Node {
    lo: [f32; 3],
    hi: [f32; 3],
}

/// The triangles of a model in an order where those near each other are near (`order`), and a
/// tree of boxes over them (`nodes`): the node of `n` triangles is followed by the tree of the
/// first `first(n)` of them, then by that of the others; with `LEAF` or fewer it is a leaf.
pub(crate) struct Index {
    order: Vec<u32>,
    nodes: Vec<Node>,
    /// How much larger the boxes are looked at (`SLACK`), in the model's units.
    slack: f64,
}

/// Leaves for `n` triangles.
fn leaves(n: usize) -> usize {
    n.div_ceil(LEAF)
}

/// How many of `n` triangles go under the first child: whole leaves, half of them.
fn first(n: usize) -> usize {
    leaves(n).div_ceil(2) * LEAF
}

/// Nodes of the tree of `n` triangles.
fn nodes_for(n: usize) -> usize {
    2 * leaves(n) - 1
}

impl Index {
    /// The index of `mesh`; `None` when `wanted` goes false before it is made.
    pub(crate) fn made(mesh: &Mesh, wanted: &AtomicBool) -> Option<Index> {
        if mesh.tris.is_empty() {
            return None;
        }
        let order = ordered(mesh, wanted)?;
        let mut nodes = vec![Node { lo: [0.0; 3], hi: [0.0; 3] }; nodes_for(order.len())];
        let Node { lo, hi } = boxes(mesh, &order, &mut nodes, wanted)?;
        let size = (0..3).map(|k| f64::from(hi[k]) - f64::from(lo[k])).fold(0.0, f64::max);
        let far = lo.iter().chain(&hi).map(|v| f64::from(v.abs())).fold(0.0, f64::max);
        Some(Index { order, nodes, slack: SLACK * size + 1e-9 * far })
    }

    /// As `super::hit`, looking only at the triangles whose boxes the ray goes through, nearest
    /// first.
    pub(crate) fn hit(&self, mesh: &Mesh, origin: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]> {
        if !origin.iter().chain(&dir).all(|v| v.is_finite()) {
            return super::hit(mesh, origin, dir);
        }
        let (o, d) = (origin.map(f64::from), dir.map(f64::from));
        let mut best: Option<f64> = None;
        // Nodes to look at: (node, first triangle, triangles, where the ray enters its box).
        let mut stack = vec![(0usize, 0usize, self.order.len(), 0.0f64)];
        while let Some((i, start, n, enter)) = stack.pop() {
            if best.is_some_and(|b| enter > b) {
                continue;
            }
            if n <= LEAF {
                for &t in &self.order[start..start + n] {
                    if let Some(k) = super::along(mesh, &mesh.tris[t as usize], o, d)
                        && best.is_none_or(|b| k < b)
                    {
                        best = Some(k);
                    }
                }
                continue;
            }
            let m = first(n);
            let (a, b) = ((i + 1, start, m), (i + 1 + nodes_for(m), start + m, n - m));
            let (ea, eb) = (self.enters(a.0, o, d), self.enters(b.0, o, d));
            // The nearer is looked at first: pushed last.
            let mut kids = [(a, ea), (b, eb)];
            if ea < eb {
                kids.swap(0, 1);
            }
            for ((j, s, c), e) in kids {
                if let Some(e) = e {
                    stack.push((j, s, c, e));
                }
            }
        }
        best.map(|k| [0, 1, 2].map(|i| (o[i] + d[i] * k) as f32))
    }

    /// Where the ray from `o` along `d` enters the box of node `i` made larger by `slack`
    /// (0 from inside it); `None` when it misses it or the box is behind.
    fn enters(&self, i: usize, o: [f64; 3], d: [f64; 3]) -> Option<f64> {
        let Node { lo, hi } = self.nodes[i];
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for k in 0..3 {
            let (l, h) = (f64::from(lo[k]) - self.slack, f64::from(hi[k]) + self.slack);
            if d[k] == 0.0 {
                if o[k] < l || o[k] > h {
                    return None;
                }
                continue;
            }
            let (a, b) = ((l - o[k]) / d[k], (h - o[k]) / d[k]);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }
}

/// The triangles in the order of their middles along a curve that goes through the model's box
/// from near to near (Morton's, 10 bits for each axis), the same place in the order of the file;
/// `None` when no longer `wanted`.
fn ordered(mesh: &Mesh, wanted: &AtomicBool) -> Option<Vec<u32>> {
    let lo: [f32; 3] = std::array::from_fn(|k| mesh.center[k] - mesh.half[k]);
    let scale: [f32; 3] = std::array::from_fn(|k| if mesh.half[k] > 0.0 { 1023.0 / (2.0 * mesh.half[k]) } else { 0.0 });
    let mut keyed: Vec<u64> = Vec::with_capacity(mesh.tris.len());
    for (part, tris) in mesh.tris.chunks(1 << 20).enumerate() {
        if !wanted.load(Ordering::Relaxed) {
            return None;
        }
        keyed.extend(tris.iter().enumerate().map(|(i, t)| {
            let cell = std::array::from_fn(|k| {
                let middle = t.iter().map(|&v| mesh.pos[v as usize][k]).sum::<f32>() / 3.0;
                ((middle - lo[k]) * scale[k]).clamp(0.0, 1023.0) as u32
            });
            u64::from(morton(cell)) << 32 | (part << 20 | i) as u64
        }));
    }
    keyed.sort_unstable();
    wanted.load(Ordering::Relaxed).then(|| keyed.iter().map(|&k| k as u32).collect())
}

/// The three cells' bits one after the other: x, y, z, x, y, z…
fn morton(cell: [u32; 3]) -> u32 {
    let spread = |v: u32| {
        let mut x = v & 0x3ff;
        x = (x | x << 16) & 0x0300_00ff;
        x = (x | x << 8) & 0x0300_f00f;
        x = (x | x << 4) & 0x030c_30c3;
        (x | x << 2) & 0x0924_9249
    };
    spread(cell[0]) | spread(cell[1]) << 1 | spread(cell[2]) << 2
}

/// Fills `nodes`, the tree of the triangles `order` (`Index`), with their boxes; the box of
/// them all, or `None` when no longer `wanted`.
fn boxes(mesh: &Mesh, order: &[u32], nodes: &mut [Node], wanted: &AtomicBool) -> Option<Node> {
    let n = order.len();
    let b = if n <= LEAF {
        let mut b = Node { lo: [f32::MAX; 3], hi: [f32::MIN; 3] };
        for p in order.iter().flat_map(|&t| mesh.tris[t as usize]).map(|v| mesh.pos[v as usize]) {
            for k in 0..3 {
                b.lo[k] = b.lo[k].min(p[k]);
                b.hi[k] = b.hi[k].max(p[k]);
            }
        }
        b
    } else {
        if n >= 1 << 16 && !wanted.load(Ordering::Relaxed) {
            return None;
        }
        let m = first(n);
        let (left, right) = nodes[1..].split_at_mut(nodes_for(m));
        let (a, c) = (boxes(mesh, &order[..m], left, wanted)?, boxes(mesh, &order[m..], right, wanted)?);
        Node { lo: std::array::from_fn(|k| a.lo[k].min(c.lo[k])), hi: std::array::from_fn(|k| a.hi[k].max(c.hi[k])) }
    };
    nodes[0] = b;
    Some(b)
}

#[cfg(test)]
impl Finder {
    /// Tests only: until what `hit` uses for `mesh` is ready, 60 s at most (three times as long on
    /// the CI).
    pub(crate) fn wait(&mut self, mesh: &Arc<Mesh>) {
        let wait = crate::test_wait::Wait::within(60);
        while mesh.tris.len() >= INDEX_FROM && self.index(mesh).is_none() {
            wait.check(|| "the index".into());
            std::thread::yield_now();
        }
    }

    /// Tests only: whether an index is kept, or being made.
    pub(crate) fn holds(&self) -> bool {
        self.of.is_some()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::render3d::View;

    /// A surface of `n` × `n` squares, two triangles each, with heights that go up and down.
    pub(crate) fn hills(n: u32) -> Mesh {
        surface(n, 0.0, true)
    }

    /// As `hills`, all moved by `by`, flat without `up_and_down`.
    fn surface(n: u32, by: f32, up_and_down: bool) -> Mesh {
        let height = |x: u32, y: u32| ((x * 7919 + y * 104_729) % 97) as f32 * 0.01 + (x as f32 * 0.05).sin() * 3.0 + (y as f32 * 0.03).cos() * 2.0;
        let height = move |x, y| if up_and_down { height(x, y) } else { 0.0 };
        let pos = (0..=n).flat_map(|y| (0..=n).map(move |x| [x as f32 + by, y as f32 + by, height(x, y) + by])).collect();
        let tris: Vec<[u32; 3]> = (0..n)
            .flat_map(|y| {
                (0..n).flat_map(move |x| {
                    let (a, c) = (y * (n + 1) + x, (y + 1) * (n + 1) + x);
                    [[a, a + 1, c + 1], [a, c + 1, c]]
                })
            })
            .collect();
        let mut b = crate::model::Builder::up_to(crate::model_limit::PLY_BINARY);
        b.add(pos, tris, |_| None).unwrap();
        b.finish(true).unwrap()
    }

    /// The triangles `along` looks at for `f`, on one thread.
    fn looked<T: Send>(f: impl FnOnce() -> T + Send) -> (T, usize) {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.install(|| {
            super::super::LOOKED.with(|n| n.set(0));
            let out = f();
            (out, super::super::LOOKED.with(std::cell::Cell::get))
        })
    }

    /// Audit 6.15 (b), R6: the point under the pointer, on a model of 80 000 triangles, is
    /// looked for among the triangles near the pointer's ray, not among all of them.
    #[test]
    fn audit_r6_hit_looks_near() {
        let m = Arc::new(hills(200));
        let mut finder = Finder::default();
        finder.wait(&m);
        let ((), looked) = looked(|| {
            for i in 0..100 {
                let (x, y) = ((i * 37 % 200) as f32 + 0.3, (i * 53 % 200) as f32 + 0.6);
                assert!(finder.hit(&m, [x, y, 50.0], [0.0, 0.0, -1.0]).is_some(), "ray {i}");
            }
        });
        println!("{} triangles: {looked} looked at for 100 points", m.tris.len());
        assert!(looked < 100 * 1000, "triangles looked at for 100 points: {looked}");
    }

    /// A model of `n` triangles here and there, many of them thin as a line, around `at`.
    fn scattered(n: usize, at: f32) -> Mesh {
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut r = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut pos = Vec::new();
        for i in 0..n {
            let a: [f32; 3] = std::array::from_fn(|_| at + r() * 20.0);
            let b: [f32; 3] = std::array::from_fn(|k| a[k] + r() * 2.0 - 1.0);
            // One in three as thin as a line: its third corner on the first two's line, almost.
            let c: [f32; 3] = if i % 3 == 0 {
                let f = r();
                std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f + (r() - 0.5) * 1e-5)
            } else {
                std::array::from_fn(|k| a[k] + r() * 2.0 - 1.0)
            };
            pos.extend([a, b, c]);
        }
        let tris: Vec<[u32; 3]> = (0..n as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        let mut b = crate::model::Builder::up_to(crate::model_limit::PLY_BINARY);
        b.add(pos, tris, |_| None).unwrap();
        b.finish(false).unwrap()
    }

    /// Audit 6.15 (b), R6: through the index, the point found is the one found looking at every
    /// triangle, ray by ray: from the camera, turned and level with the model, from inside,
    /// along the axes, at corners and edges, on models far from 0 and with triangles thin as a
    /// line.
    #[test]
    fn audit_r6_index_finds_as_before() {
        let models = [hills(60), surface(50, 0.0, false), surface(50, 100_000.0, true), scattered(3000, 0.0), scattered(3000, -3000.0)];
        let views = [View::default(), View::angles(0.0, 0.0), View::angles(1.3, 0.0), View::angles(0.7, 1.4), View::angles(-2.5, -0.3), View::angles(3.1, std::f32::consts::FRAC_PI_2)];
        let mut met = 0;
        for (mi, m) in models.iter().enumerate() {
                        let index = Index::made(m, &AtomicBool::new(true)).unwrap();
            let same = |o: [f32; 3], d: [f32; 3], what: &str| {
                let found = index.hit(m, o, d);
                assert_eq!(found, super::super::hit(m, o, d), "model {mi}, {what}: {o:?} {d:?}");
                usize::from(found.is_some())
            };
            for (vi, view) in views.iter().enumerate() {
                for zoom in [1.0, 6.0] {
                    let view = View { zoom, ..*view };
                    for y in (0..600).step_by(53) {
                        for x in (0..800).step_by(67) {
                            let (o, d) = crate::render3d::ray(m, &view, [800.0, 600.0], [x as f32 + 0.5, y as f32 + 0.25]);
                            met += same(o, d, &format!("view {vi}, zoom {zoom}"));
                        }
                    }
                }
            }
            // Through corners and along edges, from near and from inside the model.
            for (ti, t) in m.tris.iter().enumerate().step_by(211) {
                let [a, b, c] = t.map(|v| m.pos[v as usize]);
                let mid: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.0);
                let half_ab: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k]) / 2.0);
                for to in [a, b, half_ab, mid] {
                    for from in [m.center, [to[0] + 3.0, to[1] - 2.0, to[2] + 7.0], [to[0], to[1], to[2] + 5.0], [to[0] + 1.0, to[1], to[2]]] {
                        let d: [f32; 3] = std::array::from_fn(|k| to[k] - from[k]);
                        met += same(from, d, &format!("triangle {ti}"));
                    }
                }
                // The ray in the triangle's own plane, along its first edge.
                let d: [f32; 3] = std::array::from_fn(|k| b[k] - a[k]);
                let from: [f32; 3] = std::array::from_fn(|k| a[k] - d[k]);
                met += same(from, d, &format!("triangle {ti}, in its plane"));
            }
            // Along the axes, with zeros of both signs, and rays that cannot go anywhere.
            for d in [[0.0, 0.0, -1.0], [-0.0, 0.0, 1.0], [1.0, -0.0, 0.0], [0.0, -1.0, -0.0], [0.0; 3], [f32::NAN, 0.0, 1.0], [f32::INFINITY, 0.0, 0.0]] {
                for &v in m.pos.iter().step_by(1009) {
                    let from = [v[0] + 0.01, v[1] + 0.02, v[2] + 0.03];
                    met += same(from, d, "axis");
                    met += same(v, d, "axis, from a corner");
                }
            }
        }
        println!("{met} rays met the model");
        assert!(met > 4000, "{met}");
    }

    /// Audit 6.15 (b), R6: an index no longer wanted is not finished; the finder follows the
    /// model measured, and lets its index go with `forget` and for a small model.
    #[test]
    fn audit_r6_finder_follows_the_model() {
        assert!(Index::made(&hills(60), &AtomicBool::new(false)).is_none());
        let (a, b) = (Arc::new(hills(200)), Arc::new(surface(200, 5.0, false)));
        let mut finder = Finder::default();
        let (o, d) = ([50.3, 60.6, 50.0], [0.0, 0.0, -1.0]);
        for m in [&a, &b, &a] {
            finder.wait(m);
            assert_eq!(finder.hit(m, o, d), super::super::hit(m, o, d));
        }
        assert_ne!(finder.hit(&a, o, d), finder.hit(&b, o, d));
        finder.forget();
        assert!(finder.of.is_none());
        // A small model after a large one: the large one's index goes.
        finder.wait(&a);
        let small = Arc::new(hills(20));
        assert_eq!(finder.hit(&small, o, d), super::super::hit(&small, o, d));
        assert!(finder.of.is_none(), "the index of the model before kept");
    }

    /// Audit 6.15 (b), R6: what Measure costs on a large model, `--release`: the sizes measured
    /// once (time and memory at most), the point under the pointer (time on one core and on
    /// all, triangles looked at).
    #[test]
    #[ignore = "only prints the times and the memory, large models: --release --nocapture"]
    fn audit_r6_cost() {
        for n in [1000, 2236] {
            let m = Arc::new(hills(n));
            let tris = m.tris.len();
            let t = std::time::Instant::now();
            let (_, peak) = crate::test_alloc::peak(|| super::super::sizes(&m));
            println!("{tris} triangles: sizes in {:.2?}, {} MB at most", t.elapsed(), peak >> 20);
            let rays: Vec<[f32; 3]> = (0..50).map(|i| [(i * 37 % n) as f32 + 0.3, (i * 53 % n) as f32 + 0.6, 50.0]).collect();
            let each = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0 / rays.len() as f64;
            let t = std::time::Instant::now();
            let ((), seen) = looked(|| rays.iter().for_each(|&o| assert!(super::super::hit(&m, o, [0.0, 0.0, -1.0]).is_some())));
            println!("  scan: {:.2} ms for each point on one core, {} triangles looked at", each(t), seen / rays.len());
            let t = std::time::Instant::now();
            rays.iter().for_each(|&o| assert!(super::super::hit(&m, o, [0.0, 0.0, -1.0]).is_some()));
            println!("  scan: {:.2} ms for each point on all the cores", each(t));
            let t = std::time::Instant::now();
            let (index, peak) = crate::test_alloc::peak(|| Index::made(&m, &AtomicBool::new(true)).unwrap());
            let kept = index.order.capacity() * 4 + index.nodes.capacity() * std::mem::size_of::<Node>();
            println!("  index: made in {:.2?} on one core, {} MB at most, {} MB kept ({:.1} bytes for each triangle)", t.elapsed(), peak >> 20, kept >> 20, kept as f64 / tris as f64);
            let t = std::time::Instant::now();
            let ((), seen) = looked(|| rays.iter().for_each(|&o| assert!(index.hit(&m, o, [0.0, 0.0, -1.0]).is_some())));
            println!("  index: {:.4} ms for each point, {} triangles looked at", each(t), seen / rays.len());
        }
    }
}
