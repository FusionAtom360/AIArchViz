//! Where a click meets the model, and which way that face looks (T-592).

use archviz_core::{Direction, Uuid};

use super::{Model, intersect};
use crate::camera::{Camera, P3};

/// The element a ray met, the point, and the normal of the triangle there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strike {
    pub(crate) id: Uuid,
    pub(crate) kind: &'static str,
    pub(crate) point: P3,
    pub(crate) normal: P3,
}

/// The plan normal 90 degrees counterclockwise from a wall's direction: the
/// way its left face looks.
pub(crate) fn left_normal(direction: Direction) -> (i128, i128) {
    match direction {
        Direction::PosX => (0, 1),
        Direction::PosY => (-1, 0),
        Direction::NegX => (0, -1),
        Direction::NegY => (1, 0),
    }
}

impl Model {
    /// [`Model::pick`], with the point met and the face's normal.
    pub(crate) fn strike(&self, camera: &Camera, at: [f64; 2], size: [f64; 2]) -> Option<Strike> {
        let hit = self.pick(camera, at, size)?;
        let item = self.items.get(hit.item)?;
        let d = camera.ray(at, size);
        let [a, b, c] = *item.triangles.iter().find(|t| {
            let [a, b, c] = t.map(|p| camera.relative(p));
            intersect(d, a, b, c) == Some(hit.depth)
        })?;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        // From a corner, since the camera sees points relative to its eye.
        let corner = camera.relative(a);
        let point = std::array::from_fn(|k| a[k] + (d[k] * hit.depth - corner[k]).round() as i128);
        Some(Strike {
            id: item.id,
            kind: item.kind,
            point,
            normal,
        })
    }
}
