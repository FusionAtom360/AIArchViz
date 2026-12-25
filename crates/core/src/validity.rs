//! Validity invariants (spec 7.7; Q-27 to Q-29).
//!
//! `validate` checks, in order:
//!
//! 1. every wall has positive length along its direction, with its nodes on
//!    one line; a wall that fails is reported and left out of the checks
//!    below, with the openings it hosts, so it cannot hide other problems;
//! 2. no two walls on one storey overlap unless they share a node (a
//!    declared join); overlap means their exact footprints share area, so
//!    touching is allowed; a demolished wall is left out of this check and
//!    of the wall checks of 5 (DEC-16);
//! 3. every opening lies inside its host's full-thickness stretch, the
//!    minimum jamb distance from either end, and between base and top;
//! 4. every Space and Slab outline is a simple rectilinear polygon; every
//!    roof is well defined, and every wall that follows a roof names one and
//!    lies inside its footprint plus overhangs (DEC-6);
//!
//! 5. no occurrence overlaps a wall or another occurrence (plan area and
//!    height range both shared) unless one is marked `overlap_allowed`; no
//!    clearance zone is entered by a wall or by an occurrence at the same
//!    height; every driving MinClearance holds, measured exactly between
//!    footprints (a wall by its footprint's bounding rectangle) (Q-32).
//!
//! 6. every styled door's clearance zone is clear (`door_zone`; DEC-62);
//!    these violations are advisory.
//!
//! 7. every styled door and window can be built in its style at its size
//!    (`opening_model`; T-651); advisory too, and it is then drawn plain.
//!
//! Each violation has a key (kind and sorted entity ids). A violation whose
//! key is in the document's `acknowledged` set does not block commit (Q-28).

use std::collections::BTreeSet;

use crate::document::{
    ConstraintKind, ConstraintStatus, Direction, Document, Function, Placement, Point,
    ViolationKey, ViolationKind, Wall, WallTop,
};
use crate::geometry::{
    GeometryError, OpeningProblem, opening_violations, ring, twice_area, wall_geometry,
    wall_profiles,
};
use crate::identity::Uuid;
use crate::items::{Rect, bounding_rect, clearance_zone, footprint, gaps, height_range_under};
use crate::length::Length;
use crate::mount::Overhead;
use crate::space::SpaceError;
use crate::space::{boundary_outline, space_boundary};

/// What exactly is wrong.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// node_b is `length` from node_a along the wall's direction (zero or less).
    NonPositiveLength { length: Length },
    /// The nodes are `offset` apart across the wall's direction.
    NotOnOneLine { offset: Length },
    /// The two walls' footprints share area.
    Overlap,
    /// Every problem with one opening.
    Opening(Vec<OpeningProblem>),
    /// Why the outline is not a simple rectilinear polygon.
    Outline(SpaceError),
    /// A clearance zone is entered by a wall or another occurrence.
    Blocked,
    /// Why a roof is not well defined.
    Roof(crate::roof::RoofProblem),
    /// What is wrong with a wall that follows a roof (DEC-6).
    WallTop(WallTopProblem),
    /// The footprints are `dx` and `dy` apart, closer than `required` (Q-32).
    TooClose {
        dx: Length,
        dy: Length,
        required: Length,
    },
    /// Less free wall beside a barn door than its leaf needs (DEC-62).
    SlideTooShort { free: Length, needed: Length },
    /// Why a door or window cannot be built in its style; it is drawn plain.
    StyleDoesNotFit { why: String },
}

/// What is wrong with a wall that follows a roof (DEC-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WallTopProblem {
    /// The roof it names does not exist.
    UnknownRoof,
    /// Its footprint is not inside the roof's footprint plus overhangs.
    OutsideRoof,
}

/// One failed invariant.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Violation {
    pub key: ViolationKey,
    pub detail: Detail,
    /// Marked Acknowledged by the user: reported but not blocking.
    pub acknowledged: bool,
}

/// Every violation in `document`, sorted by key.
pub fn validate(document: &Document, min_jamb: Length) -> Result<Vec<Violation>, GeometryError> {
    let mut found: Vec<(ViolationKey, Detail)> = Vec::new();
    let key = |kind, mut entities: Vec<Uuid>| {
        entities.sort();
        ViolationKey { kind, entities }
    };

    // 1. Positive length, nodes on one line.
    let mut bad = BTreeSet::new();
    for (id, w) in &document.walls {
        let node = |n: Uuid| {
            document
                .nodes
                .get(&n)
                .ok_or(GeometryError::UnknownEntity { id: n })
        };
        let (a, b) = (node(w.node_a)?, node(w.node_b)?);
        let offset = |from: Length, to: Length| {
            to.nanometers()
                .checked_sub(from.nanometers())
                .ok_or(GeometryError::Overflow)
        };
        let (dx, dy) = (offset(a.x, b.x)?, offset(a.y, b.y)?);
        let (along, across, dir) = match w.direction {
            Direction::PosX => (dx, dy, 1),
            Direction::NegX => (dx, dy, -1),
            Direction::PosY => (dy, dx, 1),
            Direction::NegY => (dy, dx, -1),
        };
        let detail = if across != 0 {
            Some(Detail::NotOnOneLine {
                offset: Length::from_nanometers(
                    across.checked_abs().ok_or(GeometryError::Overflow)?,
                ),
            })
        } else {
            let length = along.checked_mul(dir).ok_or(GeometryError::Overflow)?;
            (length <= 0).then_some(Detail::NonPositiveLength {
                length: Length::from_nanometers(length),
            })
        };
        if let Some(detail) = detail {
            bad.insert(*id);
            found.push((key(ViolationKind::WallLength, vec![*id]), detail));
        }
    }

    // The rest of the checks run without the bad walls and their openings.
    let mut sound = document.clone();
    sound.walls.retain(|id, _| !bad.contains(id));
    sound.openings.retain(|_, o| !bad.contains(&o.host));
    sound.occurrences.retain(|_, o| match &o.placement {
        Placement::WallMounted { wall, .. } => !bad.contains(wall),
        _ => true,
    });

    // 2. Overlapping walls without a declared join. A demolished wall
    // neither overlaps nor is overlapped (DEC-16).
    let geometry = wall_geometry(&sound)?;
    let walls: Vec<(&Uuid, &Wall, &Vec<Point>)> = sound
        .walls
        .iter()
        .filter(|(_, w)| w.function != Function::Demolished)
        .filter_map(|(id, w)| geometry.get(id).map(|g| (id, w, &g.footprint)))
        .collect();
    for (i, (ia, wa, pa)) in walls.iter().enumerate() {
        for (ib, wb, pb) in walls.iter().skip(i + 1) {
            let joined = [wa.node_a, wa.node_b]
                .iter()
                .any(|n| *n == wb.node_a || *n == wb.node_b);
            if wa.storey == wb.storey && !joined && interiors_overlap(pa, pb)? {
                found.push((
                    key(ViolationKind::WallOverlap, vec![**ia, **ib]),
                    Detail::Overlap,
                ));
            }
        }
    }

    // 3. Openings inside their host.
    let mut by_opening: std::collections::BTreeMap<Uuid, Vec<OpeningProblem>> =
        std::collections::BTreeMap::new();
    for v in opening_violations(&sound, min_jamb)? {
        by_opening.entry(v.opening).or_default().push(v.problem);
    }
    for (id, problems) in by_opening {
        found.push((
            key(ViolationKind::OpeningOutsideHost, vec![id]),
            Detail::Opening(problems),
        ));
    }

    // 4. Space and Slab outlines.
    for id in sound.spaces.keys() {
        if let Err(e) = space_boundary(&sound, *id) {
            found.push((
                key(ViolationKind::SpaceOutline, vec![*id]),
                Detail::Outline(e),
            ));
        }
    }
    for (id, slab) in &sound.slabs {
        if let Err(e) = boundary_outline(&sound, &slab.boundary) {
            found.push((
                key(ViolationKind::SlabOutline, vec![*id]),
                Detail::Outline(e),
            ));
        }
    }

    // Roofs (6.5, Q-44, Q-45).
    for id in sound.roofs.keys() {
        if let Err(problem) = crate::roof::roof_geometry(&sound, *id) {
            found.push((
                key(ViolationKind::RoofDefinition, vec![*id]),
                Detail::Roof(problem),
            ));
        }
    }

    // Walls that follow a roof (DEC-6).
    for (id, w) in &sound.walls {
        let WallTop::Roof { roof } = &w.top else {
            continue;
        };
        if !sound.roofs.contains_key(roof) {
            found.push((
                key(ViolationKind::WallTop, vec![*id]),
                Detail::WallTop(WallTopProblem::UnknownRoof),
            ));
            continue;
        }
        let (Ok(outline), Some(g)) = (crate::roof::roof_outline(&sound, *roof), geometry.get(id))
        else {
            continue;
        };
        if !inside(&g.footprint, &outline)? {
            found.push((
                key(ViolationKind::WallTop, vec![*id]),
                Detail::WallTop(WallTopProblem::OutsideRoof),
            ));
        }
    }

    // 5. Occurrences: overlap, clearance zones, MinClearance (Q-32).
    // What hangs from the ceiling is measured from what is over it, which
    // both checks ask for.
    let over = Overhead::new(&sound);
    occurrence_checks(&over, &geometry, &mut found)?;

    // 6. Door clearance zones, which never block (DEC-62). Two barn doors
    // may each report the other, under one key.
    crate::door_zone::check_doors(&over, &geometry, &mut found)?;

    // 7. Styles that cannot be built, which never block.
    crate::opening_model::check_styles(&sound, &geometry, &mut found);

    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    Ok(found
        .into_iter()
        .map(|(key, detail)| Violation {
            acknowledged: document.acknowledged.contains(&key),
            key,
            detail,
        })
        .collect())
}

/// A wall as the occurrence checks see it: id, wall, footprint, base and top.
type WallBox<'d> = (Uuid, &'d Wall, &'d Vec<Point>, (Length, Length));

/// An occurrence as the checks see it.
struct Item<'d> {
    id: Uuid,
    occurrence: &'d crate::document::Occurrence,
    footprint: Rect,
    zone: Rect,
    heights: (Length, Length),
}

pub(crate) fn rect_points(r: &Rect) -> Vec<Point> {
    vec![
        r.min,
        Point {
            x: r.max.x,
            y: r.min.y,
        },
        r.max,
        Point {
            x: r.min.x,
            y: r.max.y,
        },
    ]
}

fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn heights_overlap(a: (Length, Length), b: (Length, Length)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

fn occurrence_checks(
    over: &Overhead<'_>,
    geometry: &std::collections::BTreeMap<Uuid, crate::geometry::WallGeometry>,
    found: &mut Vec<(ViolationKey, Detail)>,
) -> Result<(), GeometryError> {
    let document = over.document;
    let key = |kind, mut entities: Vec<Uuid>| {
        entities.sort();
        ViolationKey { kind, entities }
    };
    let items = document
        .occurrences
        .iter()
        .map(|(id, o)| {
            Ok(Item {
                id: *id,
                occurrence: o,
                footprint: footprint(document, *id)?,
                zone: clearance_zone(document, *id)?,
                heights: height_range_under(over, *id)?,
            })
        })
        .collect::<Result<Vec<_>, GeometryError>>()?;
    let profiles = wall_profiles(document)?;
    let walls: Vec<WallBox<'_>> = document
        .walls
        .iter()
        .filter(|(_, w)| w.function != Function::Demolished)
        .filter_map(|(id, w)| {
            let g = geometry.get(id)?;
            let p = profiles.get(id)?;
            Some((*id, w, &g.footprint, (p.base, p.top)))
        })
        .collect();
    let zone_used = |i: &Item| i.zone != i.footprint;
    for (n, a) in items.iter().enumerate() {
        // Against walls.
        for (wid, w, poly, wh) in &walls {
            if w.storey != a.occurrence.storey || a.occurrence.overlap_allowed {
                continue;
            }
            if heights_overlap(a.heights, *wh)
                && interiors_overlap(&rect_points(&a.footprint), poly)?
            {
                found.push((
                    key(ViolationKind::OccurrenceOverlap, vec![a.id, *wid]),
                    Detail::Overlap,
                ));
            }
            if zone_used(a)
                && heights_overlap(a.heights, *wh)
                && interiors_overlap(&rect_points(&a.zone), poly)?
            {
                found.push((
                    key(ViolationKind::ClearanceZone, vec![a.id, *wid]),
                    Detail::Blocked,
                ));
            }
        }
        // Against other occurrences.
        for (m, b) in items.iter().enumerate() {
            if m == n || a.occurrence.storey != b.occurrence.storey {
                continue;
            }
            let exempt = a.occurrence.overlap_allowed || b.occurrence.overlap_allowed;
            let stacked = heights_overlap(a.heights, b.heights);
            if m > n && !exempt && stacked && rects_overlap(&a.footprint, &b.footprint) {
                found.push((
                    key(ViolationKind::OccurrenceOverlap, vec![a.id, b.id]),
                    Detail::Overlap,
                ));
            }
            if zone_used(a) && !exempt && stacked && rects_overlap(&a.zone, &b.footprint) {
                found.push((
                    key(ViolationKind::ClearanceZone, vec![a.id, b.id]),
                    Detail::Blocked,
                ));
            }
        }
    }
    // MinClearance (7.1): exact distance between footprints, compared squared.
    let rect_of = |id: Uuid| -> Result<Rect, GeometryError> {
        if document.occurrences.contains_key(&id) {
            return footprint(document, id);
        }
        let g = geometry
            .get(&id)
            .ok_or(GeometryError::UnknownEntity { id })?;
        bounding_rect(&g.footprint).ok_or(GeometryError::UnknownEntity { id })
    };
    for (id, c) in &document.constraints {
        let ConstraintKind::MinClearance {
            object,
            other,
            value,
        } = c.kind
        else {
            continue;
        };
        if c.status != ConstraintStatus::Driving {
            continue;
        }
        if !document.occurrences.contains_key(&object) {
            return Err(GeometryError::UnknownEntity { id: object });
        }
        let (a, b) = (rect_of(object)?, rect_of(other)?);
        let n = |l: Length| i128::from(l.nanometers());
        let (dx, dy) = gaps(a, b);
        let v = n(value);
        // A gap as long as the clearance meets it, and squaring only
        // shorter ones cannot overflow.
        let short = |gap: i128| gap < v.abs();
        if short(dx) && short(dy) && dx * dx + dy * dy < v * v {
            let len = |v: i128| {
                i64::try_from(v)
                    .map(Length::from_nanometers)
                    .map_err(|_| GeometryError::Overflow)
            };
            found.push((
                key(ViolationKind::MinClearance, vec![*id]),
                Detail::TooClose {
                    dx: len(dx)?,
                    dy: len(dy)?,
                    required: value,
                },
            ));
        }
    }
    Ok(())
}

/// Whether any violation is unacknowledged and of a kind that blocks commit
/// (7.7, DEC-62).
pub fn blocks_commit(violations: &[Violation]) -> bool {
    violations
        .iter()
        .any(|v| !v.acknowledged && v.key.kind.blocks_commit())
}

/// Drops acknowledgments whose violation no longer occurs (Q-28).
pub fn prune_acknowledged(document: &mut Document, violations: &[Violation]) {
    let current: BTreeSet<&ViolationKey> = violations.iter().map(|v| &v.key).collect();
    document.acknowledged.retain(|k| current.contains(k));
}

mod overlap;

use overlap::inside;
pub(crate) use overlap::interiors_overlap;

#[cfg(test)]
mod occurrence_tests;
#[cfg(test)]
mod tests;
