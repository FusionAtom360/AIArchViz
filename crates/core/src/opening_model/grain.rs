//! Which way the wood grain runs on each board of a door (T-627, DEC-485).
//! A finish's texture has its grain up the image, so a rail, a casing head or
//! a brace takes texture coordinates turned to run along it.

use super::ModelSolid;
use crate::length::Length;
use crate::model_mesh::box_uv;

/// The direction of a board's grain in x and z, `z` never negative.
pub(super) type Grain = [i128; 2];

const UPRIGHT: Grain = [0, 1];

/// Along a diagonal edge, when the longest edge of the face of the wall is
/// one; across for a solid over twice as wide as it is high; else up.
pub(super) fn grain_of(solid: &ModelSolid) -> Grain {
    let mut longest = (0, UPRIGHT);
    let mut low = [i128::MAX; 2];
    let mut high = [i128::MIN; 2];
    for face in solid {
        for (i, point) in face.iter().enumerate() {
            let at = across_and_up(point);
            low = [low[0].min(at[0]), low[1].min(at[1])];
            high = [high[0].max(at[0]), high[1].max(at[1])];
            let Some(next) = face.get(i + 1).or(face.first()) else {
                continue;
            };
            let to = across_and_up(next);
            let edge = [to[0] - at[0], to[1] - at[1]];
            let squared = edge[0] * edge[0] + edge[1] * edge[1];
            if squared > longest.0 {
                longest = (squared, edge);
            }
        }
    }
    let [dx, dz] = longest.1;
    if dx != 0 && dz != 0 {
        if dz < 0 { [-dx, -dz] } else { [dx, dz] }
    } else if high[0] - low[0] > 2 * (high[1] - low[1]) {
        [1, 0]
    } else {
        UPRIGHT
    }
}

fn across_and_up(p: &[Length; 3]) -> [i128; 2] {
    [p[0], p[2]].map(|v| i128::from(v.nanometers()))
}

/// The texture coordinates of `p` on a face with the normal `face`, in
/// millionths of a meter, `v` along the grain.
pub(super) fn grain_uv(grain: Grain, face: [i128; 3], p: &[Length; 3]) -> [i64; 2] {
    let [dx, dz] = grain;
    if grain == UPRIGHT {
        return box_uv(face, p);
    }
    let [nx, ny, nz] = face.map(i128::unsigned_abs);
    if ny >= nx && ny >= nz {
        // A face of the wall: turn x and z to lie along the grain.
        let [x, z] = across_and_up(p);
        let length = i128::try_from((dx * dx + dz * dz).unsigned_abs().isqrt())
            .unwrap_or(i128::MAX)
            .max(1);
        let side = if face[1] > 0 { -1 } else { 1 };
        // Nanometers to millionths of a meter.
        return [side * (x * dz - z * dx), -(x * dx + z * dz)]
            .map(|v| i64::try_from((v / length).div_euclid(1000)).unwrap_or(0));
    }
    let [u, v] = box_uv(face, p);
    // The top and bottom edges of a board that lies across.
    if nz > nx && dx.unsigned_abs() > dz.unsigned_abs() {
        [v, u]
    } else {
        [u, v]
    }
}

#[cfg(test)]
mod tests {
    use super::super::ModelFace;
    use super::*;

    fn point([x, y, z]: [i64; 3]) -> [Length; 3] {
        [x, y, z].map(|v| Length::from_nanometers(v * 1_000_000))
    }

    /// The face of the wall of a solid, `ring` in x and z, in millimeters.
    fn solid(ring: [[i64; 2]; 4]) -> ModelSolid {
        let face: ModelFace = ring.iter().map(|[x, z]| point([*x, 0, *z])).collect();
        vec![face]
    }

    #[test]
    fn the_grain_runs_along_a_board() {
        let stile = solid([[0, 0], [100, 0], [100, 2000], [0, 2000]]);
        assert_eq!(grain_of(&stile), UPRIGHT);
        // A panel a little wider than it is high keeps its grain up.
        let panel = solid([[0, 0], [300, 0], [300, 200], [0, 200]]);
        assert_eq!(grain_of(&panel), UPRIGHT);
        let rail = solid([[0, 0], [900, 0], [900, 100], [0, 100]]);
        assert_eq!(grain_of(&rail), [1, 0]);
        let brace = solid([[0, 0], [100, 0], [700, 800], [600, 800]]);
        let [dx, dz] = grain_of(&brace);
        assert_eq!((dx * 4, dz > 0), (dz * 3, true));
    }

    #[test]
    fn turned_coordinates_run_along_the_grain() {
        // A face looking out of the wall, toward -y.
        let front = [0, -1, 0];
        let at = point([300, 0, 400]);
        assert_eq!(grain_uv(UPRIGHT, front, &at), box_uv(front, &at));
        // Across: v runs with x, u with z.
        assert_eq!(grain_uv([1, 0], front, &at), [-400_000, -300_000]);
        // Along a 3-4-5 diagonal, a point on it is 0.5 m along and 0 across.
        assert_eq!(grain_uv([600, 800], front, &at), [0, -500_000]);
        // The top edge of a rail has its grain along x as well.
        let top = [0, 0, 1];
        let [u, v] = box_uv(top, &at);
        assert_eq!(grain_uv([1, 0], top, &at), [v, u]);
    }
}
