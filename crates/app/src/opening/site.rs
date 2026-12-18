use super::*;

/// A click on a wall: where along the host the opening's anchor edge lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub host: Uuid,
    /// The host's along axis.
    pub along: Axis,
    /// +1 if coordinates on `along` grow toward the host's node_b.
    pub dir: i64,
    /// The snapped coordinate on `along`.
    pub at: i64,
    /// The line across the host at `at`, for drawing.
    pub across: (World, World),
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

fn point(axis: Axis, along_value: i64, other: i64) -> World {
    match axis {
        Axis::X => (along_value, other),
        Axis::Y => (other, along_value),
    }
}

/// The site a click at `pointer` would make: the wall under it, and the
/// pointer's coordinate along that wall snapped to a reference on the grid
/// or to the grid step, kept inside the wall's footprint.
pub fn site(scene: &Scene, pointer: World, tolerance: i64, step: i64) -> Option<Site> {
    site_of(
        scene,
        scene.wall_at(pointer, tolerance)?,
        pointer,
        tolerance,
        step,
    )
}

/// The site a click at `pointer` would make on `host`, if it lies on that
/// wall: the second side of an opening (T-252).
pub fn site_on(
    scene: &Scene,
    host: Uuid,
    pointer: World,
    tolerance: i64,
    step: i64,
) -> Option<Site> {
    let wall = scene.walls.iter().find(|w| w.id == host)?;
    let near = |axis: Axis| {
        let all = wall.footprint.iter().map(|p| on(axis, *p));
        let v = on(axis, pointer);
        all.clone()
            .min()
            .is_some_and(|lo| v >= lo.saturating_sub(tolerance))
            && all
                .max()
                .is_some_and(|hi| v <= hi.saturating_add(tolerance))
    };
    (near(Axis::X) && near(Axis::Y))
        .then(|| site_of(scene, wall, pointer, tolerance, step))
        .flatten()
}

fn site_of(
    scene: &Scene,
    wall: &WallShape,
    pointer: World,
    tolerance: i64,
    step: i64,
) -> Option<Site> {
    let axis = along(wall.direction);
    let (lo, hi) = (
        wall.footprint.iter().map(|p| on(axis, *p)).min()?,
        wall.footprint.iter().map(|p| on(axis, *p)).max()?,
    );
    let raw = on(axis, pointer).clamp(lo, hi);
    let at = snap(raw, &scene.references(axis, None), tolerance, step)
        .value
        .clamp(lo, hi);
    let (face_a, face_b) = (wall.left, wall.right);
    Some(Site {
        host: wall.id,
        along: axis,
        dir: sign(wall.direction),
        at,
        across: (point(axis, at, face_a), point(axis, at, face_b)),
    })
}

/// How the plan names a reference and its coordinate on `axis`.
pub(super) fn coordinate(doc: &Document, reference: &Reference, axis: Axis) -> Option<i64> {
    reference_coordinate(doc, reference, axis)
        .ok()
        .map(Length::nanometers)
}

/// The reference to start from for a click at `at` on `host`: the face of
/// the wall meeting the host's nearer end that lies nearest the click, else
/// the node at that end. Ties go to the lower wall id, then the left face.
pub fn default_reference(doc: &Document, scene: &Scene, site: &Site) -> Option<Picked> {
    let host = doc.walls.get(&site.host)?;
    let (a, b) = ends(doc, site)?;
    let near = if (i128::from(site.at) - i128::from(a)).abs()
        <= (i128::from(site.at) - i128::from(b)).abs()
    {
        host.node_a
    } else {
        host.node_b
    };
    nearest_face(doc, scene, site, near)
}

/// The host's node_a and node_b coordinates on its along axis.
pub(super) fn ends(doc: &Document, site: &Site) -> Option<(i64, i64)> {
    let host = doc.walls.get(&site.host)?;
    let node_coordinate = |id: &Uuid| {
        let n = doc.nodes.get(id)?;
        Some(match site.along {
            Axis::X => n.x.nanometers(),
            Axis::Y => n.y.nanometers(),
        })
    };
    Some((
        node_coordinate(&host.node_a)?,
        node_coordinate(&host.node_b)?,
    ))
}

/// The face nearest the site of a wall across the host at the node `near`,
/// else that node.
fn nearest_face(doc: &Document, scene: &Scene, site: &Site, near: Uuid) -> Option<Picked> {
    let mut best: Option<(i128, Reference, String)> = None;
    for (id, w) in &doc.walls {
        if *id == site.host || (w.node_a != near && w.node_b != near) {
            continue;
        }
        // Only a wall across the host has faces on the host's axis.
        let Some(shape) = scene.walls.iter().find(|s| s.id == *id) else {
            continue;
        };
        if shape.across != site.along {
            continue;
        }
        for (side, c, what) in [
            (WallSide::Left, shape.left, "left"),
            (WallSide::Right, shape.right, "right"),
        ] {
            let d = (i128::from(c) - i128::from(site.at)).abs();
            if best.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
                best = Some((
                    d,
                    Reference::WallFace {
                        wall: *id,
                        side,
                        boundary: 0,
                    },
                    format!("{} {what} face", shape.label),
                ));
            }
        }
    }
    if let Some((_, reference, name)) = best {
        return Some(Picked {
            reference,
            axis: Some(site.along),
            name,
        });
    }
    let n = doc.nodes.get(&near)?;
    Some(Picked {
        reference: Reference::Node { node: near },
        axis: None,
        name: format!("node at ({}, {})", format_length(n.x), format_length(n.y)),
    })
}

/// The edge nearer the reference: Start when the anchor lies toward node_b
/// of it (or on it), else End.
pub fn nearer_edge(site: &Site, reference: i64) -> OpeningEdge {
    if i128::from(site.dir) * (i128::from(site.at) - i128::from(reference)) >= 0 {
        OpeningEdge::Start
    } else {
        OpeningEdge::End
    }
}

/// The signed offset from `reference` to the anchor edge at the site,
/// positive toward node_b; None if it does not fit.
pub fn offset(site: &Site, reference: i64) -> Option<Length> {
    let d = i128::from(site.dir) * (i128::from(site.at) - i128::from(reference));
    i64::try_from(d).ok().map(Length::from_nanometers)
}
