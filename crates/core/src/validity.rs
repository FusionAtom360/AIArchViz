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
use crate::items::{Rect, bounding_rect, clearance_zone, footprint, gaps, height_range};
use crate::length::Length;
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
    occurrence_checks(&sound, &geometry, &mut found)?;

    found.sort_by(|a, b| a.0.cmp(&b.0));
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
    document: &Document,
    geometry: &std::collections::BTreeMap<Uuid, crate::geometry::WallGeometry>,
    found: &mut Vec<(ViolationKey, Detail)>,
) -> Result<(), GeometryError> {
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
                heights: height_range(document, *id)?,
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

/// Whether convex polygon `a` lies inside simple polygon `b`, touching
/// allowed: every vertex of `a` is inside or on `b`, and no vertex of `b`
/// is strictly inside `a` (exact).
fn inside(a: &[Point], b: &[Point]) -> Result<bool, GeometryError> {
    let xy = |p: &Point| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()));
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().map(xy).collect(), b.iter().map(xy).collect());
    // None when a product does not fit i128 (T-283).
    let cross = |o: (i128, i128), p: (i128, i128), q: (i128, i128)| {
        let left = (p.0 - o.0).checked_mul(q.1 - o.1)?;
        left.checked_sub((p.1 - o.1).checked_mul(q.0 - o.0)?)
    };
    let in_or_on = |p: (i128, i128)| {
        let mut crossings = false;
        for (s, t) in ring(&b) {
            let on_line = cross(s, t, p)? == 0;
            let within = p.0 >= s.0.min(t.0)
                && p.0 <= s.0.max(t.0)
                && p.1 >= s.1.min(t.1)
                && p.1 <= s.1.max(t.1);
            if on_line && within {
                return Some(true);
            }
            // Ray to +x: count edges straddling p's y, half-open.
            if (s.1 > p.1) != (t.1 > p.1) {
                let side = cross(s, t, p)?;
                if (t.1 > s.1) == (side > 0) {
                    crossings = !crossings;
                }
            }
        }
        Some(crossings)
    };
    let orient = twice_area(&a)?.signum();
    let strictly_in_a = |p: (i128, i128)| {
        ring(&a).try_fold(true, |all, (s, t)| {
            Some(all && cross(s, t, p)?.signum() * orient > 0)
        })
    };
    for &p in &a {
        if !in_or_on(p).ok_or(GeometryError::Overflow)? {
            return Ok(false);
        }
    }
    for &p in &b {
        if strictly_in_a(p).ok_or(GeometryError::Overflow)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether two convex polygons share area (separating axis test, exact).
/// Polygons that only touch along an edge or at a point do not.
pub(crate) fn interiors_overlap(a: &[Point], b: &[Point]) -> Result<bool, GeometryError> {
    let xy = |p: &Point| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()));
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().map(xy).collect(), b.iter().map(xy).collect());
    for poly in [&a, &b] {
        for (p, q) in ring(poly) {
            let axis = (p.1 - q.1, q.0 - p.0);
            if axis == (0, 0) {
                continue;
            }
            let project = |pts: &[(i128, i128)]| {
                let it: Option<Vec<i128>> = pts
                    .iter()
                    .map(|v| {
                        let x = v.0.checked_mul(axis.0)?;
                        x.checked_add(v.1.checked_mul(axis.1)?)
                    })
                    .collect();
                let it = it.ok_or(GeometryError::Overflow)?;
                Ok::<_, GeometryError>((it.iter().copied().min(), it.iter().copied().max()))
            };
            let ((Some(a0), Some(a1)), (Some(b0), Some(b1))) = (project(&a)?, project(&b)?) else {
                return Ok(false);
            };
            if a1 <= b0 || b1 <= a0 {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether any violation is unacknowledged and so blocks commit (7.7).
pub fn blocks_commit(violations: &[Violation]) -> bool {
    violations.iter().any(|v| !v.acknowledged)
}

/// Drops acknowledgments whose violation no longer occurs (Q-28).
pub fn prune_acknowledged(document: &mut Document, violations: &[Violation]) {
    let current: BTreeSet<&ViolationKey> = violations.iter().map(|v| &v.key).collect();
    document.acknowledged.retain(|k| current.contains(k));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::MIN_JAMB_DISTANCE;
    use crate::document::*;
    use crate::identity::LabelAllocator;
    use crate::space::PolygonError;
    use crate::units::ProjectUnit;

    const IN: i64 = 25_400_000;

    fn len(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    fn uid(kind: u8, n: u8) -> Uuid {
        let mut b = [0u8; 16];
        b[0] = kind;
        b[15] = n;
        Uuid::from_bytes(b)
    }
    fn node_id(n: u8) -> Uuid {
        uid(1, n)
    }
    fn wall_id(n: u8) -> Uuid {
        uid(2, n)
    }

    const STOREY: Uuid = Uuid::from_bytes([8; 16]);

    fn sourced(nm: i64) -> Sourced<Length> {
        Sourced {
            value: len(nm),
            source: Source::UserStated,
        }
    }

    fn base() -> Document {
        let mut doc = Document::new(
            Project {
                id: uid(9, 0),
                name: "T".into(),
                default_unit: ProjectUnit::Inches,
            },
            Building {
                id: uid(9, 1),
                name: "B".into(),
            },
        );
        doc.storeys.insert(
            STOREY,
            Storey {
                name: "Ground".into(),
                elevation: sourced(0),
                floor_to_floor: sourced(120 * IN),
                default_ceiling_height: sourced(108 * IN),
            },
        );
        doc.layer_sets.insert(
            uid(5, 0),
            LayerSet {
                name: "4 in".into(),
                layers: vec![Layer {
                    material: uid(6, 0),
                    thickness: sourced(4 * IN),
                    core: true,
                }],
            },
        );
        doc
    }

    fn node(doc: &mut Document, n: u8, x: i64, y: i64) {
        doc.nodes.insert(
            node_id(n),
            Node {
                x: len(x * IN),
                y: len(y * IN),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
    }

    fn wall(doc: &mut Document, n: u8, a: u8, b: u8, direction: Direction) {
        let mut labels = LabelAllocator::new();
        doc.walls.insert(
            wall_id(n),
            Wall {
                label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
                storey: STOREY,
                node_a: node_id(a),
                node_b: node_id(b),
                direction,
                layer_set: uid(5, 0),
                left_extent: sourced(2 * IN),
                base_offset: sourced(0),
                top: WallTop::Storey,
                join_priority: 0,
                function: Function::New,
            },
        );
    }

    /// A closed 240 x 144 in room of four walls, with a space and a slab.
    fn room() -> Document {
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 240, 0);
        node(&mut doc, 3, 240, 144);
        node(&mut doc, 4, 0, 144);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 2, 3, Direction::PosY);
        wall(&mut doc, 3, 3, 4, Direction::NegX);
        wall(&mut doc, 4, 4, 1, Direction::NegY);
        doc.spaces.insert(
            uid(11, 0),
            Space {
                storey: STOREY,
                name: "Room".into(),
                seed: Point {
                    x: len(120 * IN),
                    y: len(72 * IN),
                },
                boundary: vec![],
                finishes: Finishes {
                    floor: None,
                    walls: None,
                    ceiling: None,
                },
            },
        );
        doc.slabs.insert(
            uid(12, 0),
            Slab {
                storey: STOREY,
                boundary: Boundary::FromSpace { space: uid(11, 0) },
                thickness: sourced(4 * IN),
                elevation: sourced(0),
            },
        );
        doc
    }

    fn check(doc: &Document) -> Vec<Violation> {
        validate(doc, MIN_JAMB_DISTANCE).unwrap_or_else(|e| panic!("{e}"))
    }

    fn keys(v: &[Violation]) -> Vec<(ViolationKind, Vec<Uuid>)> {
        v.iter()
            .map(|v| (v.key.kind, v.key.entities.clone()))
            .collect()
    }

    fn move_node(doc: &mut Document, n: u8, x: i64, y: i64) {
        if let Some(nd) = doc.nodes.get_mut(&node_id(n)) {
            nd.x = len(x * IN);
            nd.y = len(y * IN);
        }
    }

    #[test]
    fn a_valid_room_has_no_violations() {
        assert_eq!(check(&room()), vec![]);
    }

    /// Invariant 1: every wall has positive length.
    #[test]
    fn walls_must_have_positive_length() {
        let mut doc = room();
        // Pull node 2 back past node 1: wall 1 (+X) now runs backwards.
        move_node(&mut doc, 2, -10, 0);
        move_node(&mut doc, 3, -10, 144);
        let v = check(&doc);
        let w1 = v.iter().find(|v| {
            v.key
                == ViolationKey {
                    kind: ViolationKind::WallLength,
                    entities: vec![wall_id(1)],
                }
        });
        assert_eq!(
            w1.map(|v| v.detail.clone()),
            Some(Detail::NonPositiveLength {
                length: len(-10 * IN)
            })
        );
        // Zero length.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 0, 0);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        assert_eq!(
            check(&doc).first().map(|v| v.detail.clone()),
            Some(Detail::NonPositiveLength { length: len(0) })
        );
        // Nodes not on one line.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 50, 3);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        assert_eq!(
            check(&doc).first().map(|v| v.detail.clone()),
            Some(Detail::NotOnOneLine {
                offset: len(3 * IN)
            })
        );
    }

    #[test]
    fn node_offsets_at_the_i64_limits_are_an_overflow_error() {
        let at = |doc: &mut Document, n: u8, x: i64, y: i64| {
            node(doc, n, 0, 0);
            if let Some(nd) = doc.nodes.get_mut(&node_id(n)) {
                nd.x = len(x);
                nd.y = len(y);
            }
        };
        let (lo, hi) = (i64::MIN + 1, i64::MAX);
        // Along: REVIEW-1 H-1 repro, a +X wall from x = -(2^63 - 1) to 2^63 - 1.
        let mut doc = base();
        at(&mut doc, 1, lo, 0);
        at(&mut doc, 2, hi, 0);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        assert_eq!(
            validate(&doc, MIN_JAMB_DISTANCE),
            Err(GeometryError::Overflow)
        );
        // Backwards along a -X wall.
        let mut doc = base();
        at(&mut doc, 1, hi, 0);
        at(&mut doc, 2, i64::MIN, 0);
        wall(&mut doc, 1, 1, 2, Direction::NegX);
        assert_eq!(
            validate(&doc, MIN_JAMB_DISTANCE),
            Err(GeometryError::Overflow)
        );
        // Across, on +Y and -Y walls.
        for direction in [Direction::PosY, Direction::NegY] {
            let mut doc = base();
            at(&mut doc, 1, lo, 0);
            at(&mut doc, 2, hi, IN);
            wall(&mut doc, 1, 1, 2, direction);
            assert_eq!(
                validate(&doc, MIN_JAMB_DISTANCE),
                Err(GeometryError::Overflow)
            );
        }
    }

    /// Invariant 2: walls do not overlap unless they share a node.
    #[test]
    fn walls_must_not_overlap_without_a_join() {
        // Two free walls crossing like a plus sign.
        let mut doc = base();
        node(&mut doc, 1, 0, 50);
        node(&mut doc, 2, 100, 50);
        node(&mut doc, 3, 50, 0);
        node(&mut doc, 4, 50, 100);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosY);
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
        );
        // A stem butting into a wall's middle without a shared node.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 100, 0);
        node(&mut doc, 3, 50, 0);
        node(&mut doc, 4, 50, 60);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosY);
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
        );
        // Parallel walls 3 in apart on centerlines: 4 in thick, so they overlap.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 100, 0);
        node(&mut doc, 3, 40, 3);
        node(&mut doc, 4, 140, 3);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosX);
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
        );
    }

    /// DEC-16: a demolished wall neither overlaps nor is overlapped, by a
    /// wall or by an occurrence; a new wall can replace it.
    #[test]
    fn a_demolished_wall_is_left_out_of_overlap_checks() {
        let mut doc = base();
        node(&mut doc, 1, 0, 50);
        node(&mut doc, 2, 100, 50);
        node(&mut doc, 3, 50, 0);
        node(&mut doc, 4, 50, 100);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosY);
        for (id, function) in [(1, Function::Demolished), (2, Function::Demolished)] {
            let mut d = doc.clone();
            if let Some(w) = d.walls.get_mut(&wall_id(id)) {
                w.function = function;
            }
            assert_eq!(keys(&check(&d)), vec![], "wall {id} demolished");
        }
        // Existing and new walls still overlap.
        if let Some(w) = doc.walls.get_mut(&wall_id(1)) {
            w.function = Function::Existing;
        }
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
        );
    }

    #[test]
    fn touching_joined_or_other_storey_walls_are_fine() {
        // Exactly 4 in apart: faces touch, no shared area.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 100, 0);
        node(&mut doc, 3, 0, 4);
        node(&mut doc, 4, 100, 4);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosX);
        assert_eq!(check(&doc), vec![]);
        // The plus sign again, but on another storey.
        let mut doc = base();
        node(&mut doc, 1, 0, 50);
        node(&mut doc, 2, 100, 50);
        node(&mut doc, 3, 50, 0);
        node(&mut doc, 4, 50, 100);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosY);
        let upper = doc.storeys.get(&STOREY).cloned();
        if let Some(upper) = upper {
            doc.storeys.insert(uid(8, 1), upper);
        }
        if let Some(w) = doc.walls.get_mut(&wall_id(2)) {
            w.storey = uid(8, 1);
        }
        assert_eq!(check(&doc), vec![]);
    }

    /// Invariant 3: openings lie inside their host.
    #[test]
    fn openings_must_lie_inside_their_host() {
        let mut doc = room();
        let opening = uid(10, 1);
        doc.openings.insert(
            opening,
            Opening {
                kind: OpeningKind::Door,
                host: wall_id(1),
                reference: Reference::Node { node: node_id(1) },
                anchor: OpeningEdge::Start,
                offset: sourced(220 * IN),
                width: sourced(36 * IN),
                height: sourced(130 * IN),
                sill: sourced(0),
                start: len(220 * IN),
                centered: false,
            },
        );
        let v = check(&doc);
        assert_eq!(
            keys(&v),
            vec![(ViolationKind::OpeningOutsideHost, vec![opening])]
        );
        // Every problem is reported under the one key: past the end and above the top.
        assert_eq!(
            v.first().map(|v| v.detail.clone()),
            Some(Detail::Opening(vec![
                OpeningProblem::TooCloseToEnd {
                    clearance: len(-18 * IN)
                },
                OpeningProblem::AboveTop { by: len(10 * IN) },
            ]))
        );
    }

    /// Invariant 4a: every Space outline is a simple rectilinear polygon.
    #[test]
    fn space_outlines_must_be_simple() {
        let mut doc = room();
        doc.walls.remove(&wall_id(3));
        let v = check(&doc);
        let space = v.iter().find(|v| v.key.kind == ViolationKind::SpaceOutline);
        assert_eq!(
            space.map(|v| v.detail.clone()),
            Some(Detail::Outline(SpaceError::Open { space: uid(11, 0) }))
        );
    }

    /// Invariant 4b: every Slab outline is a simple rectilinear polygon.
    #[test]
    fn slab_outlines_must_be_simple() {
        let mut doc = room();
        let pts = |v: &[(i64, i64)]| {
            v.iter()
                .map(|&(x, y)| Point {
                    x: len(x * IN),
                    y: len(y * IN),
                })
                .collect()
        };
        if let Some(slab) = doc.slabs.get_mut(&uid(12, 0)) {
            slab.boundary = Boundary::Explicit {
                points: pts(&[(0, 0), (4, 0), (4, 4), (2, 4), (2, -2), (0, -2)]),
            };
        }
        let v = check(&doc);
        assert_eq!(
            keys(&v),
            vec![(ViolationKind::SlabOutline, vec![uid(12, 0)])]
        );
        assert!(matches!(
            v.first().map(|v| &v.detail),
            Some(Detail::Outline(SpaceError::Polygon(
                PolygonError::SelfIntersecting { .. }
            )))
        ));
    }

    /// DEC-6: a wall that follows a roof must lie inside the roof's footprint
    /// plus overhangs, and name a roof that exists.
    #[test]
    fn roof_following_walls_must_lie_under_their_roof() {
        let roof = uid(15, 0);
        let mut doc = room();
        let pts = |v: &[(i64, i64)]| {
            v.iter()
                .map(|&(x, y)| Point {
                    x: len(x * IN),
                    y: len(y * IN),
                })
                .collect()
        };
        doc.roofs.insert(
            roof,
            Roof {
                storey: STOREY,
                // Over the room's exterior faces, -2 to 242 by -2 to 146 in.
                footprint: Boundary::Explicit {
                    points: pts(&[(-2, -2), (242, -2), (242, 146), (-2, 146)]),
                },
                slope_direction: Sourced {
                    value: Direction::PosY,
                    source: Source::UserStated,
                },
                high_edge_height: sourced(110 * IN),
                low_edge_height: Some(sourced(100 * IN)),
                pitch: None,
                ledger: None,
                overhang: Overhang {
                    pos_x: sourced(0),
                    neg_x: sourced(0),
                    pos_y: sourced(0),
                    neg_y: sourced(0),
                },
                thickness: sourced(6 * IN),
                fascia_depth: sourced(6 * IN),
                material_slots: Default::default(),
            },
        );
        for w in doc.walls.values_mut() {
            w.top = WallTop::Roof { roof };
        }
        assert_eq!(check(&doc), vec![]);
        // Shrink the roof by 1 in on the east: the east wall sticks out.
        if let Some(r) = doc.roofs.get_mut(&roof) {
            r.footprint = Boundary::Explicit {
                points: pts(&[(-2, -2), (241, -2), (241, 146), (-2, 146)]),
            };
        }
        let v = check(&doc);
        assert_eq!(
            keys(&v),
            vec![
                (ViolationKind::WallTop, vec![wall_id(1)]),
                (ViolationKind::WallTop, vec![wall_id(2)]),
                (ViolationKind::WallTop, vec![wall_id(3)]),
            ]
        );
        assert_eq!(
            v.first().map(|v| v.detail.clone()),
            Some(Detail::WallTop(WallTopProblem::OutsideRoof))
        );
        // A 1 in overhang on the east covers it again.
        if let Some(r) = doc.roofs.get_mut(&roof) {
            r.overhang.pos_x = sourced(IN);
        }
        assert_eq!(check(&doc), vec![]);
        // A wall naming no roof.
        if let Some(w) = doc.walls.get_mut(&wall_id(4)) {
            w.top = WallTop::Roof { roof: uid(15, 9) };
        }
        let v = check(&doc);
        assert_eq!(keys(&v), vec![(ViolationKind::WallTop, vec![wall_id(4)])]);
        assert_eq!(
            v.first().map(|v| v.detail.clone()),
            Some(Detail::WallTop(WallTopProblem::UnknownRoof))
        );
    }

    /// 7.7: the checks are the only guard against a move that carries a wall
    /// through another. Move the room's north wall onto, then past, the south wall.
    #[test]
    fn a_wall_moved_through_another_is_caught() {
        // Onto it: north wall now lies on the south wall; east and west have no length.
        let mut doc = room();
        move_node(&mut doc, 3, 240, 0);
        move_node(&mut doc, 4, 0, 0);
        let k = keys(&check(&doc));
        assert!(
            k.contains(&(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(3)])),
            "{k:?}"
        );
        assert!(
            k.contains(&(ViolationKind::WallLength, vec![wall_id(2)])),
            "{k:?}"
        );
        assert!(
            k.contains(&(ViolationKind::WallLength, vec![wall_id(4)])),
            "{k:?}"
        );
        // Through and past it: no overlap any more, but east and west now run backwards.
        let mut doc = room();
        move_node(&mut doc, 3, 240, -50);
        move_node(&mut doc, 4, 0, -50);
        let k = keys(&check(&doc));
        assert!(
            k.contains(&(ViolationKind::WallLength, vec![wall_id(2)])),
            "{k:?}"
        );
        assert!(
            k.contains(&(ViolationKind::WallLength, vec![wall_id(4)])),
            "{k:?}"
        );
        // A free wall slid sideways through a parallel one.
        let mut doc = base();
        node(&mut doc, 1, 0, 0);
        node(&mut doc, 2, 100, 0);
        node(&mut doc, 3, 0, 10);
        node(&mut doc, 4, 100, 10);
        wall(&mut doc, 1, 1, 2, Direction::PosX);
        wall(&mut doc, 2, 3, 4, Direction::PosX);
        assert_eq!(check(&doc), vec![]);
        move_node(&mut doc, 3, 0, 1);
        move_node(&mut doc, 4, 100, 1);
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
        );
    }

    #[test]
    fn acknowledged_violations_do_not_block() {
        let mut doc = room();
        doc.walls.remove(&wall_id(3));
        let v = check(&doc);
        assert!(blocks_commit(&v));
        for violation in &v {
            doc.acknowledged.insert(violation.key.clone());
        }
        let v = check(&doc);
        assert!(v.iter().all(|v| v.acknowledged));
        assert!(!blocks_commit(&v));
        // Fixing the problem and pruning drops the stale marks.
        let fixed = room();
        let mut doc_fixed = fixed.clone();
        doc_fixed.acknowledged = doc.acknowledged.clone();
        let v = check(&doc_fixed);
        assert_eq!(v, vec![]);
        prune_acknowledged(&mut doc_fixed, &v);
        assert!(doc_fixed.acknowledged.is_empty());
    }

    #[test]
    fn violations_are_sorted_and_deterministic() {
        let mut doc = room();
        doc.walls.remove(&wall_id(3));
        move_node(&mut doc, 2, -10, 0);
        let a = check(&doc);
        let b = check(&doc.clone());
        assert_eq!(a, b);
        let ks: Vec<_> = a.iter().map(|v| v.key.clone()).collect();
        let mut sorted = ks.clone();
        sorted.sort();
        assert_eq!(ks, sorted);
    }
}

#[cfg(test)]
mod occurrence_tests {
    use super::*;
    use crate::defaults::MIN_JAMB_DISTANCE;
    use crate::document::*;
    use crate::items::tests::{IN, STOREY, base, floor, len, on_wall, put, sourced, uid};

    fn check(doc: &Document) -> Vec<Violation> {
        validate(doc, MIN_JAMB_DISTANCE).unwrap_or_else(|e| panic!("{e}"))
    }

    fn keys(v: &[Violation]) -> Vec<(ViolationKind, Vec<Uuid>)> {
        v.iter()
            .map(|v| (v.key.kind, v.key.entities.clone()))
            .collect()
    }

    fn sorted(mut v: Vec<Uuid>) -> Vec<Uuid> {
        v.sort();
        v
    }

    const WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    /// Done when: floor items stay and are rechecked.
    #[test]
    fn floor_items_are_rechecked_after_a_wall_moves() {
        let mut doc = base();
        let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        assert_eq!(check(&doc), vec![]);
        // The wall moves 50 in north (its faces now at y = 48 to 52); the bench stays.
        for n in [1, 2] {
            if let Some(node) = doc.nodes.get_mut(&uid(1, n)) {
                node.y = len(50 * IN);
            }
        }
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::OccurrenceOverlap, sorted(vec![bench, WALL]))]
        );
    }

    #[test]
    fn occurrences_overlap_only_in_plan_and_height() {
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        let b = put(&mut doc, 2, floor(120, 70, 0), (120, 70));
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::OccurrenceOverlap, sorted(vec![a, b]))]
        );
        // Marked as intentionally overlapping: no violation.
        if let Some(o) = doc.occurrences.get_mut(&b) {
            o.overlap_allowed = true;
        }
        assert_eq!(check(&doc), vec![]);
        // A ceiling light over the bench shares plan area but not height.
        let mut doc = base();
        put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        put(
            &mut doc,
            2,
            Placement::CeilingMounted {
                x: sourced(100 * IN),
                y: sourced(60 * IN),
            },
            (100, 60),
        );
        assert_eq!(check(&doc), vec![]);
        // A wall-mounted cabinet sits on the wall face: touching is fine.
        let mut doc = base();
        put(&mut doc, 1, on_wall(WallSide::Left, 60, 48), (60, 14));
        assert_eq!(check(&doc), vec![]);
    }

    #[test]
    fn clearance_zones_must_stay_clear() {
        let mut doc = base();
        // Rotation 2: front faces +Y, toward the wall. Footprint y = -42 to -18.
        let bench = put(&mut doc, 1, floor(100, -30, 2), (100, -30));
        assert_eq!(check(&doc), vec![]);
        if let Some(o) = doc.occurrences.get_mut(&bench) {
            o.clearance.front = sourced(36 * IN);
        }
        let v = check(&doc);
        assert_eq!(
            keys(&v),
            vec![(ViolationKind::ClearanceZone, sorted(vec![bench, WALL]))]
        );
        assert_eq!(v.first().map(|v| v.detail.clone()), Some(Detail::Blocked));
        // Another bench standing in the zone.
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, -100, 2), (100, -100));
        if let Some(o) = doc.occurrences.get_mut(&a) {
            o.clearance.front = sourced(36 * IN);
        }
        let b = put(&mut doc, 2, floor(100, -60, 0), (100, -60));
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::ClearanceZone, sorted(vec![a, b]))]
        );
    }

    fn min_clearance(doc: &mut Document, object: Uuid, other: Uuid, value: i64) -> Uuid {
        let id = uid(3, 50);
        doc.constraints.insert(
            id,
            Constraint {
                kind: ConstraintKind::MinClearance {
                    object,
                    other,
                    value: len(value * IN),
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        id
    }

    #[test]
    fn min_clearance_is_evaluated_after_solving() {
        // A: x 76..124, y 88..112. B: x 127..175, y 116..140. Gap 3 by 4: 5 in.
        let make = |required| {
            let mut doc = base();
            let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
            let b = put(&mut doc, 2, floor(151, 128, 0), (151, 128));
            let c = min_clearance(&mut doc, a, b, required);
            (doc, c)
        };
        let (doc, _) = make(5);
        assert_eq!(check(&doc), vec![]);
        let (doc, c) = make(6);
        let v = check(&doc);
        assert_eq!(keys(&v), vec![(ViolationKind::MinClearance, vec![c])]);
        assert_eq!(
            v.first().map(|v| v.detail.clone()),
            Some(Detail::TooClose {
                dx: len(3 * IN),
                dy: len(4 * IN),
                required: len(6 * IN)
            })
        );
        // Against a wall: its footprint is y = -2 to 2; the bench starts at y = 48.
        let mut doc = base();
        let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        min_clearance(&mut doc, bench, WALL, 46);
        assert_eq!(check(&doc), vec![]);
        let mut doc = base();
        let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        let c = min_clearance(&mut doc, bench, WALL, 47);
        assert_eq!(
            keys(&check(&doc)),
            vec![(ViolationKind::MinClearance, vec![c])]
        );
        // An unknown object is an error.
        let mut doc = base();
        min_clearance(&mut doc, uid(14, 9), WALL, 1);
        assert_eq!(
            validate(&doc, MIN_JAMB_DISTANCE),
            Err(GeometryError::UnknownEntity { id: uid(14, 9) })
        );
        let _ = STOREY;
    }

    /// T-290: the actual clearance agrees with the validity check, exactly.
    #[test]
    fn the_actual_clearance_is_the_exact_distance_and_agrees_with_validate() {
        let reads = |doc: &Document, a, b, required: i64| {
            crate::assertion::clearance(doc, a, b, len(required * IN))
                .unwrap_or_else(|e| panic!("{e:?}"))
        };
        // A gap of 3 by 4 in: 5 in, met at 5, unmet at 6.
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
        let b = put(&mut doc, 2, floor(151, 128, 0), (151, 128));
        assert_eq!(reads(&doc, a, b, 5).actual, len(5 * IN));
        assert!(reads(&doc, a, b, 5).met);
        assert!(!reads(&doc, a, b, 6).met);
        // Facing each other with a 3 in gap in X only.
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
        let b = put(&mut doc, 2, floor(151, 100, 0), (151, 100));
        assert_eq!(reads(&doc, a, b, 3).actual, len(3 * IN));
        // Against a wall: footprint y = -2 to 2, the bench starts at y = 48.
        let mut doc = base();
        let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
        assert_eq!(reads(&doc, bench, WALL, 46).actual, len(46 * IN));
        assert!(reads(&doc, bench, WALL, 46).met);
        assert!(!reads(&doc, bench, WALL, 47).met);
        // Overlapping footprints read zero.
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
        let b = put(&mut doc, 2, floor(110, 100, 0), (110, 100));
        assert_eq!(reads(&doc, a, b, 1).actual, len(0));
        assert!(!reads(&doc, a, b, 1).met);
        // An unknown entity is an error.
        assert_eq!(
            crate::assertion::clearance(&doc, uid(14, 9), WALL, len(IN)),
            Err(GeometryError::UnknownEntity { id: uid(14, 9) })
        );
    }

    /// T-290: for any two boxes and any requirement, `met` is exactly
    /// "validate reports no MinClearance violation".
    #[test]
    fn met_agrees_with_validate_for_many_gaps() {
        for (dx, dy, required) in [
            (0, 0, 1),
            (3, 4, 5),
            (3, 4, 6),
            (5, 0, 5),
            (0, 7, 8),
            (9, 9, 12),
            (9, 9, 13),
        ] {
            let mut doc = base();
            let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
            let b = put(
                &mut doc,
                2,
                floor(148 + dx, 124 + dy, 0),
                (148 + dx, 124 + dy),
            );
            let c = min_clearance(&mut doc, a, b, required);
            let violated = validate(&doc, MIN_JAMB_DISTANCE)
                .unwrap_or_else(|e| panic!("{e:?}"))
                .iter()
                .any(|v| v.key.kind == ViolationKind::MinClearance && v.key.entities == vec![c]);
            let read = crate::assertion::clearance(&doc, a, b, len(required * IN))
                .unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(read.met, !violated, "gap {dx} by {dy}, required {required}");
        }
    }
}
