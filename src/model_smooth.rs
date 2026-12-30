//! Normals for the models that do not give them (scans, STL, most CAD exports): at each corner
//! the average of the faces around that point that bend less than about 45° from this one, so
//! curved surfaces look smooth and edges stay sharp.

use std::collections::HashMap;

use rayon::prelude::*;
use crate::model::vec3::{dot, sub};

/// Faces meeting at a sharper angle keep their edge (cosine of ~45°).
const CREASE: f32 = 0.70;

type V3 = [f32; 3];

fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 { a.map(|v| v / l) } else { [0.0; 3] }
}

/// Faces around a point beyond which its corners keep the face's own normal (TD7): each corner
/// looks at every face around its point, and a file with a hundred thousand triangles on one
/// point kept the reading for minutes.
const AROUND_MAX: usize = 1024;

/// The corners' normals of each triangle; zero where a triangle has no area, or its point more
/// than `AROUND_MAX` faces (the renderers then use the face's own).
pub(crate) fn normals(pos: &[V3], tris: &[[u32; 3]]) -> Vec<[V3; 3]> {
    // The same point written more than once (STL repeats it for every triangle) is one point.
    let mut ids: HashMap<[u32; 3], u32> = HashMap::with_capacity(pos.len());
    let weld: Vec<u32> = pos
        .iter()
        .map(|p| {
            let n = ids.len() as u32;
            *ids.entry(p.map(|v| (v + 0.0).to_bits())).or_insert(n)
        })
        .collect();
    // Not made unit: larger faces weigh more.
    let faces: Vec<V3> = tris
        .par_iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| pos[v as usize]);
            let (u, v) = (sub(b, a), sub(c, a));
            [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
        })
        .collect();
    let units: Vec<V3> = faces.par_iter().map(|&f| unit(f)).collect();
    // A face without area (or too large for a `f32`) bends from every other, itself too: it adds
    // to no corner, and its own have no normal. Left out of the lists, as points in one place by
    // the hundred thousand give them (TD7).
    let shaded: Vec<bool> = units.iter().map(|&u| dot(u, u) >= CREASE).collect();
    // The faces around each point, one list after the other.
    let mut start = vec![0usize; ids.len() + 1];
    for (t, _) in tris.iter().zip(&shaded).filter(|(_, s)| **s) {
        for &v in t {
            start[weld[v as usize] as usize + 1] += 1;
        }
    }
    for i in 1..start.len() {
        start[i] += start[i - 1];
    }
    let mut next = start.clone();
    let mut around = vec![0u32; start[start.len() - 1]];
    for (f, t) in tris.iter().enumerate().filter(|&(f, _)| shaded[f]) {
        for &v in t {
            let w = weld[v as usize] as usize;
            around[next[w]] = f as u32;
            next[w] += 1;
        }
    }
    tris.par_iter()
        .enumerate()
        .map(|(f, t)| {
            t.map(|v| {
                let w = weld[v as usize] as usize;
                let mut n = [0.0; 3];
                let faces_around = &around[start[w]..start[w + 1]];
                if !shaded[f] || faces_around.len() > AROUND_MAX {
                    return n;
                }
                for &g in faces_around {
                    if dot(units[g as usize], units[f]) >= CREASE {
                        n = [0, 1, 2].map(|k| n[k] + faces[g as usize][k]);
                    }
                }
                unit(n)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_across_a_gentle_fold_sharp_across_a_right_angle() {
        // Two triangles folded by 20° along the edge 0-1, each with its own copy of the points.
        let (s, c) = 20f32.to_radians().sin_cos();
        let pos = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [0.0, -c, s], [1.0, 0.0, 0.0]];
        let n = normals(&pos, &[[0, 1, 2], [3, 4, 5]]);
        // On the shared edge both corners lean the same way, half way.
        assert!((n[0][0][1] - n[1][0][1]).abs() < 1e-5 && n[0][0][1].abs() > 0.1);
        // At a right angle each face keeps its own normal.
        let pos = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        let n = normals(&pos, &[[0, 1, 2], [3, 4, 5]]);
        assert_eq!(n[0][0], [0.0, 0.0, 1.0]);
        assert_eq!(n[1][0], [0.0, 1.0, 0.0]);
    }

    /// TD7: a million points all in the same place (triangles without area, as a broken scan or
    /// a file made on purpose gives them) kept the reading for minutes: each corner went through
    /// every face around its point. Now at once, with no normal for faces without area, as before.
    #[test]
    fn td7_points_in_the_same_place() {
        const N: u32 = 333_333;
        let mut pos = vec![[0.0f32; 3]; 3 * N as usize];
        let mut tris: Vec<[u32; 3]> = (0..N).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
        // One triangle with an area beside them, sharing a point with all of them.
        pos.extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        tris.push([0, 3 * N, 3 * N + 1]);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(normals(&pos, &tris)).unwrap());
        let n = rx.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)).expect("normals still being worked out");
        assert!(n[..N as usize].iter().all(|c| *c == [[0.0; 3]; 3]));
        assert_eq!(n[N as usize], [[0.0, 0.0, 1.0]; 3]);
    }

    /// TD7: a point with more than `AROUND_MAX` faces around it (a fan, as a file made on
    /// purpose gives it) keeps the faces' own normals there; at `AROUND_MAX` it is still smooth.
    #[test]
    fn td7_a_point_with_too_many_faces() {
        // A low cone of `n` faces around its tip at the origin, its rim at z = -0.1.
        let cone = |n: u32| {
            let mut pos = vec![[0.0f32; 3]];
            pos.extend((0..n).map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                [a.cos(), a.sin(), -0.1]
            }));
            let tris: Vec<[u32; 3]> = (0..n).map(|i| [0, 1 + i, 1 + (i + 1) % n]).collect();
            normals(&pos, &tris)
        };
        let up = |c: V3| c[2] > 0.999;
        let n = cone(AROUND_MAX as u32);
        assert!(n.iter().all(|t| up(t[0])), "the tip smooth, straight up");
        let n = cone(AROUND_MAX as u32 + 1);
        assert!(n.iter().all(|t| t[0] == [0.0; 3]), "the tip with the faces' own normals");
        // The rim, with two faces at each point, as before.
        assert!(n.iter().all(|t| t[1] != [0.0; 3] && t[2] != [0.0; 3]));
    }
}
