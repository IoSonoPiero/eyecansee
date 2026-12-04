//! The point of a model under the pointer for Measure (`super::hit`), kept for the model shown.

use std::sync::Arc;

use crate::model::Mesh;

/// Finds the point under the pointer on the model measured.
#[derive(Default)]
pub(crate) struct Finder {}

impl Finder {
    /// Where the ray from `origin` along `dir` (model coordinates) first meets `mesh`: as `hit`.
    pub(crate) fn hit(&mut self, mesh: &Arc<Mesh>, origin: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]> {
        super::hit(mesh, origin, dir)
    }
}

#[cfg(test)]
impl Finder {
    /// Tests only: until what `hit` uses for `mesh` is ready.
    pub(crate) fn wait(&mut self, _mesh: &Arc<Mesh>) {}
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A surface of `n` × `n` squares, two triangles each, with heights that go up and down.
    pub(crate) fn hills(n: u32) -> Mesh {
        let height = |x: u32, y: u32| ((x * 7919 + y * 104_729) % 97) as f32 * 0.01 + (x as f32 * 0.05).sin() * 3.0 + (y as f32 * 0.03).cos() * 2.0;
        let pos = (0..=n).flat_map(|y| (0..=n).map(move |x| [x as f32, y as f32, height(x, y)])).collect();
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

    /// Audit 6.15 (b), R6: what Measure costs on a large model, `--release`: the sizes measured
    /// once (time and memory at most), the point under the pointer (time on one core and on
    /// all, triangles looked at).
    #[test]
    #[ignore]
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
            let ((), looked) = looked(|| rays.iter().for_each(|&o| assert!(super::super::hit(&m, o, [0.0, 0.0, -1.0]).is_some())));
            println!("  scan: {:.2} ms for each point on one core, {} triangles looked at", each(t), looked / rays.len());
            let t = std::time::Instant::now();
            rays.iter().for_each(|&o| assert!(super::super::hit(&m, o, [0.0, 0.0, -1.0]).is_some()));
            println!("  scan: {:.2} ms for each point on all the cores", each(t));
        }
    }
}
