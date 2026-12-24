//! The stretch of face a barn leaf can slide along (DEC-266). Walls are
//! split at every junction, so the host's face may carry on in the faces of
//! other walls.

use std::collections::{BTreeMap, BTreeSet};

use super::{Face, P, nm};
use crate::document::{Document, Function};
use crate::geometry::{GeometryError, WallGeometry, wall_profiles};
use crate::identity::Uuid;

/// A face and the walls that carry it on.
pub(super) struct Run {
    /// The extent along the host's direction.
    pub low: i128,
    pub high: i128,
    /// The walls other than the host, in the order they were added.
    pub walls: Vec<Uuid>,
}

/// The run of `face`, the face of `host` with normal `face.normal`, for a
/// leaf between the elevations `sill` and `head`. A wall carries the face on
/// when its own lies on the same line and meets it end to end, is not
/// demolished, covers both elevations, and no wall stands out from the face
/// where they meet.
pub(super) fn mount_run(
    document: &Document,
    walls: &BTreeMap<Uuid, WallGeometry>,
    host: Uuid,
    face: &Face,
    (sill, head): (i128, i128),
) -> Result<Run, GeometryError> {
    let mut run = Run {
        low: face.low,
        high: face.high,
        walls: Vec::new(),
    };
    let Some(storey) = document.walls.get(&host).map(|w| w.storey) else {
        return Ok(run);
    };
    let profiles = wall_profiles(document)?;
    let dot = |x: i128, y: i128, v: P| x * v.0 + y * v.1;
    // Faces on the same line, and the spans along it of what stands out.
    let mut flush = BTreeMap::new();
    let mut out = Vec::new();
    for (id, w) in &document.walls {
        if *id == host || w.storey != storey || w.function == Function::Demolished {
            continue;
        }
        let (Some(g), Some(p)) = (walls.get(id), profiles.get(id)) else {
            continue;
        };
        let at = |v: P| g.footprint.iter().map(move |q| dot(nm(q.x), nm(q.y), v));
        let (Some(inner), Some(outer)) = (at(face.normal).min(), at(face.normal).max()) else {
            continue;
        };
        if outer == face.at {
            if nm(p.base) <= sill && head <= nm(p.top) {
                let other = Face::of(&g.footprint, face.along, face.side)?;
                flush.insert(*id, (other.low, other.high));
            }
        } else if outer > face.at && inner <= face.at && nm(p.base) < head && sill < nm(p.top) {
            let (Some(a), Some(b)) = (at(face.along).min(), at(face.along).max()) else {
                continue;
            };
            out.push((a, b));
        }
    }
    let open = |s: i128| !out.iter().any(|(a, b)| *a <= s && s <= *b);
    let mut used = BTreeSet::new();
    loop {
        let next = flush.iter().find(|(id, (low, high))| {
            !used.contains(*id)
                && ((*high == run.low && open(run.low)) || (*low == run.high && open(run.high)))
        });
        let Some((id, (low, high))) = next else {
            return Ok(run);
        };
        used.insert(*id);
        run.walls.push(*id);
        run.low = run.low.min(*low);
        run.high = run.high.max(*high);
    }
}
