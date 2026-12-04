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
