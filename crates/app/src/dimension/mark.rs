use super::*;

/// Where a picked reference lies in the plan, for its highlight (T-204c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A wall face or center: the line across the wall at its coordinate,
    /// along the wall's length.
    Segment(World, World),
    /// A datum line at this X.
    XLine(i64),
    /// A datum line at this Y.
    YLine(i64),
    /// A point datum.
    Point(World),
}

/// The mark of `picked` in `scene`, read from the same coordinates `pick`
/// chooses between; None if the scene no longer holds it.
pub fn mark(scene: &Scene, picked: &Picked) -> Option<Mark> {
    match picked.reference {
        Reference::Datum { datum } => {
            let d = scene.datums.iter().find(|d| d.id == datum)?;
            Some(match d.geometry {
                DatumGeometry::Point { x, y } => Mark::Point((x.nanometers(), y.nanometers())),
                DatumGeometry::XLine { x } => Mark::XLine(x.nanometers()),
                DatumGeometry::YLine { y } => Mark::YLine(y.nanometers()),
            })
        }
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => {
            let w = scene.walls.iter().find(|w| w.id == wall)?;
            let (c, _, _) = wall_references(w)?
                .into_iter()
                .find(|(_, r, _)| *r == picked.reference)?;
            let along = w.footprint.iter().map(|p| match w.across {
                Axis::X => p.1,
                Axis::Y => p.0,
            });
            let (lo, hi) = (along.clone().min()?, along.max()?);
            Some(match w.across {
                Axis::X => Mark::Segment((c, lo), (c, hi)),
                Axis::Y => Mark::Segment((lo, c), (hi, c)),
            })
        }
        Reference::Node { node } => {
            // The wall whose end this is on the picked axis: across its
            // thickness at the node's coordinate along it.
            let (w, k) = scene.walls.iter().find_map(|w| {
                let k = w.nodes.iter().position(|n| *n == node)?;
                (Some(along_of(w)) == picked.axis).then_some((w, k))
            })?;
            let (lo, hi) = (w.left.min(w.right), w.left.max(w.right));
            let e = w.ends[k];
            Some(match w.across {
                Axis::X => Mark::Segment((lo, e.1), (hi, e.1)),
                Axis::Y => Mark::Segment((e.0, lo), (e.0, hi)),
            })
        }
        Reference::OpeningEdge { opening, edge } => {
            let o = scene.openings.iter().find(|o| o.id == opening)?;
            let c = i64::try_from(opening_edge_coordinate(scene, o, edge)?).ok()?;
            let host = scene.walls.iter().find(|w| w.id == o.host)?;
            let (a, b) = (host.left.min(host.right), host.left.max(host.right));
            Some(match o.along {
                Axis::X => Mark::Segment((c, a), (c, b)),
                Axis::Y => Mark::Segment((a, c), (b, c)),
            })
        }
        Reference::ItemEdge { item, side } => {
            let o = scene.occurrences.iter().find(|o| o.id == item)?;
            let (_, axis, c) = o.edges.iter().find(|(s, _, _)| *s == side)?;
            Some(match axis {
                Axis::X => Mark::Segment((*c, o.rect.0.1), (*c, o.rect.1.1)),
                Axis::Y => Mark::Segment((o.rect.0.0, *c), (o.rect.1.0, *c)),
            })
        }
        Reference::ItemCenter { item } => {
            let o = scene.occurrences.iter().find(|o| o.id == item)?;
            Some(Mark::Point(o.center))
        }
    }
}
