//! Wall profiles, the voids openings cut in them, and opening violations.

use super::*;

/// The void an opening cuts in its host's elevation profile (Q-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Void {
    pub opening: Uuid,
    /// Start and end edges on the host's along axis (start nearer node_a).
    pub start: Length,
    pub end: Length,
    /// Absolute elevations: storey elevation + sill, and sill + height.
    pub sill: Length,
    pub head: Length,
}

/// A wall's elevation profile: along its axis in its direction, and up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallProfile {
    /// The outermost extent of the wall's end cuts, at node_a's and node_b's ends.
    pub start: Length,
    pub end: Length,
    /// The stretch where the wall has its full thickness on both faces.
    pub full_start: Length,
    pub full_end: Length,
    /// Absolute elevations of the wall's base and of the highest point of
    /// its top edge.
    pub base: Length,
    pub top: Length,
    /// The top edge: (along coordinate, absolute elevation) vertices in the
    /// wall's direction, from `start` to `end`.
    pub top_edge: Vec<(Length, Length)>,
    /// Ordered along the wall.
    pub voids: Vec<Void>,
}

/// What is wrong with an opening's fit in its host (7.7, Q-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpeningProblem {
    /// Width or height is zero or negative.
    NonPositiveSize,
    /// Closer than the minimum jamb distance to the start of the
    /// full-thickness stretch; negative clearance means outside it.
    TooCloseToStart { clearance: Length },
    /// The same at the end.
    TooCloseToEnd { clearance: Length },
    /// The sill is below the wall's base by this much.
    BelowBase { by: Length },
    /// The head is above the wall's top by this much; for a wall that
    /// follows a roof, at or above it (DEC-6).
    AboveTop { by: Length },
}

/// One problem with one opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningViolation {
    pub opening: Uuid,
    pub problem: OpeningProblem,
}

/// Every wall's elevation profile with its openings' voids.
pub fn wall_profiles(document: &Document) -> Result<BTreeMap<Uuid, WallProfile>, GeometryError> {
    let walls = walls(document)?;
    let (_, cuts) = joins(document, &walls)?;
    // Each roof a wall follows: its geometry and storey elevation, or None
    // while it is not well defined.
    let mut roofs = BTreeMap::new();
    for w in document.walls.values() {
        if let WallTop::Roof { roof } = &w.top
            && !roofs.contains_key(roof)
        {
            let defined = crate::roof::roof_geometry(document, *roof)
                .ok()
                .filter(|g| g.low_height.is_some())
                .and_then(|g| {
                    let r = document.roofs.get(roof)?;
                    let s = document.storeys.get(&r.storey)?;
                    Some((g, i128::from(s.elevation.value.nanometers())))
                });
            roofs.insert(*roof, defined);
        }
    }
    let to_len = |v: i128| {
        i64::try_from(v)
            .map(Length::from_nanometers)
            .map_err(|_| GeometryError::Overflow)
    };
    let mut out = BTreeMap::new();
    for (i, w) in walls.iter().enumerate() {
        let wall = document
            .walls
            .get(&w.id)
            .ok_or(GeometryError::UnknownEntity { id: w.id })?;
        let storey = document
            .storeys
            .get(&wall.storey)
            .ok_or(GeometryError::UnknownEntity { id: wall.storey })?;
        let elevation = i128::from(storey.elevation.value.nanometers());
        let base = elevation + i128::from(wall.base_offset.value.nanometers());
        let storey_top = elevation + i128::from(storey.floor_to_floor.value.nanometers());
        let roof = match &wall.top {
            WallTop::Roof { roof } => roofs.get(roof).and_then(Option::as_ref),
            _ => None,
        };
        let cut = |end: usize, at: i128| cuts.get(&(i, end)).copied().unwrap_or(Cut::Square(at));
        let [ua, ub] = w.ends;
        let dir = w.frame.dir;
        // Outermost and innermost of the two faces' cuts, seen along the direction.
        let span = |c: Cut, toward: i128| {
            let (p, q) = (c.at(w.left_face)?, c.at(w.right_face)?);
            let (lo, hi) = (p.min(q), p.max(q));
            Ok::<_, GeometryError>(if toward > 0 { (hi, lo) } else { (lo, hi) })
        };
        let (start, full_start) = span(cut(0, ua), -dir)?;
        let (end, full_end) = span(cut(1, ub), dir)?;
        let mut voids: Vec<(i128, Void)> = Vec::new();
        for (id, o) in document.openings.iter().filter(|(_, o)| o.host == w.id) {
            let s0 = i128::from(o.start.nanometers());
            let sill = elevation + i128::from(o.sill.value.nanometers());
            let void = Void {
                opening: *id,
                start: o.start,
                end: to_len(s0 + dir * i128::from(o.width.value.nanometers()))?,
                sill: to_len(sill)?,
                head: to_len(sill + i128::from(o.height.value.nanometers()))?,
            };
            voids.push((s0 * dir, void));
        }
        voids.sort_by_key(|a| (a.0, a.1.opening));
        // Top edge vertices: ends, face cuts and void edges, in direction order.
        let mut along: Vec<i128> = vec![start, end, full_start, full_end];
        for (_, v) in &voids {
            along.push(i128::from(v.start.nanometers()));
            along.push(i128::from(v.end.nanometers()));
        }
        along.sort_by_key(|u| u * dir);
        along.dedup();
        let height = |u: i128| -> Result<i128, GeometryError> {
            let Some((g, level)) = roof else {
                return Ok(match &wall.top {
                    WallTop::Height { height } => base + i128::from(height.value.nanometers()),
                    _ => storey_top,
                });
            };
            let under = |s: i128| {
                g.underside(to_len(s)?)
                    .map(|h| level + i128::from(h.nanometers()))
                    .map_err(|_| GeometryError::Overflow)
            };
            let wall_axis = if w.frame.along_x { Axis::X } else { Axis::Y };
            if g.axis() == wall_axis {
                under(u)
            } else {
                Ok(under(w.left_face)?.max(under(w.right_face)?))
            }
        };
        let mut top_edge = Vec::with_capacity(along.len());
        for u in along {
            top_edge.push((to_len(u)?, to_len(height(u)?)?));
        }
        let top = top_edge
            .iter()
            .map(|e| e.1)
            .max()
            .unwrap_or(Length::from_nanometers(0));
        out.insert(
            w.id,
            WallProfile {
                start: to_len(start)?,
                end: to_len(end)?,
                full_start: to_len(full_start)?,
                full_end: to_len(full_end)?,
                base: to_len(base)?,
                top,
                top_edge,
                voids: voids.into_iter().map(|(_, v)| v).collect(),
            },
        );
    }
    Ok(out)
}

/// Every opening that does not lie fully inside its host (7.7, Q-22), in
/// opening id order.
pub fn opening_violations(
    document: &Document,
    min_jamb: Length,
) -> Result<Vec<OpeningViolation>, GeometryError> {
    let profiles = wall_profiles(document)?;
    let jamb = i128::from(min_jamb.nanometers());
    let n = |l: Length| i128::from(l.nanometers());
    let to_len = |v: i128| {
        i64::try_from(v)
            .map(Length::from_nanometers)
            .map_err(|_| GeometryError::Overflow)
    };
    let mut out = Vec::new();
    for (id, o) in &document.openings {
        let host = document
            .walls
            .get(&o.host)
            .ok_or(GeometryError::UnknownEntity { id: o.host })?;
        let p = profiles
            .get(&o.host)
            .ok_or(GeometryError::UnknownEntity { id: o.host })?;
        let mut push = |problem| {
            out.push(OpeningViolation {
                opening: *id,
                problem,
            })
        };
        if o.width.value.nanometers() <= 0 || o.height.value.nanometers() <= 0 {
            push(OpeningProblem::NonPositiveSize);
            continue;
        }
        let Some(v) = p.voids.iter().find(|v| v.opening == *id) else {
            continue;
        };
        let dir = frame(host.direction).dir;
        let before = (n(v.start) - n(p.full_start)) * dir;
        if before < jamb {
            push(OpeningProblem::TooCloseToStart {
                clearance: to_len(before)?,
            });
        }
        let after = (n(p.full_end) - n(v.end)) * dir;
        if after < jamb {
            push(OpeningProblem::TooCloseToEnd {
                clearance: to_len(after)?,
            });
        }
        if v.sill < p.base {
            push(OpeningProblem::BelowBase {
                by: to_len(n(p.base) - n(v.sill))?,
            });
        }
        // The lower of the top at the void's two edges; a roof-following
        // top must stay above the head (DEC-6).
        let top_at = |u: Length| p.top_edge.iter().find(|e| e.0 == u).map(|e| e.1);
        let top = match (top_at(v.start), top_at(v.end)) {
            (Some(a), Some(b)) => a.min(b),
            _ => p.top,
        };
        let follows_roof = matches!(host.top, WallTop::Roof { .. });
        if v.head > top || (follows_roof && v.head >= top) {
            push(OpeningProblem::AboveTop {
                by: to_len(n(v.head) - n(top))?,
            });
        }
    }
    Ok(out)
}
