//! The normals round hardware is shaded with (DEC-498): at a corner, the
//! faces of the same solid that turn little from one another share one.

use super::{ModelPoint, ModelSolid, face_vector, unit_normal};
use crate::model_mesh::MODEL_UNIT;

/// The cosine of 50 degrees in millionths: the sides of a rod or a disc are
/// shaded as one surface, and the corner of a box or a cap stays sharp.
const CREASE: i128 = 642_788;

/// One normal per face of `solid`.
pub(super) fn face_normals(solid: &ModelSolid) -> Vec<[i32; 3]> {
    solid
        .iter()
        .map(|face| unit_normal(face_vector(face)))
        .collect()
}

/// The normal at `point` on the face whose normal is `face`: the mean of the
/// normals of the solid's faces that meet there and turn little from it.
pub(super) fn corner_normal(
    solid: &ModelSolid,
    normals: &[[i32; 3]],
    face: [i32; 3],
    point: &ModelPoint,
) -> [i32; 3] {
    let unit = i128::from(MODEL_UNIT);
    let mut sum = [0i128; 3];
    for (other, normal) in solid.iter().zip(normals) {
        let cosine: i128 = face
            .iter()
            .zip(normal)
            .map(|(a, b)| i128::from(*a) * i128::from(*b))
            .sum();
        if cosine >= CREASE * unit * unit / 1_000_000 && other.contains(point) {
            for (s, n) in sum.iter_mut().zip(normal) {
                *s += i128::from(*n);
            }
        }
    }
    unit_normal(sum)
}
