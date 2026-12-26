use super::*;

pub(super) fn opening_id(n: u8) -> Uuid {
    uid(10, n)
}

/// An opening with its solved start already stored, all sizes in inches.
pub(super) fn put_opening(
    doc: &mut Document,
    n: u8,
    host: u8,
    start: i64,
    width: i64,
    height: i64,
    sill: i64,
) {
    doc.openings.insert(
        opening_id(n),
        Opening {
            kind: OpeningKind::Window,
            host: wall_id(host),
            reference: Reference::Node { node: node_id(1) },
            anchor: OpeningEdge::Start,
            offset: sourced(0),
            width: sourced(width * IN),
            height: sourced(height * IN),
            sill: sourced(sill * IN),
            start: len(start * IN),
            centered: false,
            style: None,
            material: None,
        },
    );
}

fn free_wall(direction: Direction) -> Document {
    let (a, b) = if direction == PosX {
        (0, 100)
    } else {
        (100, 0)
    };
    build(
        &[(1, a, 0), (2, b, 0)],
        &[(1, spec(1, 2, direction, &[4], 2, 0))],
    )
}

fn inches(l: Length) -> i64 {
    l.nanometers() / IN
}

#[test]
fn profile_and_voids_of_a_free_wall() -> Result<(), GeometryError> {
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 10, 36, 80, 0);
    put_opening(&mut doc, 2, 1, 60, 30, 48, 36);
    let p = wall_profiles(&doc)?.remove(&wall_id(1));
    let p = p.ok_or(GeometryError::UnknownEntity { id: wall_id(1) })?;
    assert_eq!(
        [p.start, p.end, p.full_start, p.full_end, p.base, p.top].map(inches),
        [0, 100, 0, 100, 0, 120]
    );
    let voids: Vec<_> = p
        .voids
        .iter()
        .map(|v| (v.opening, [v.start, v.end, v.sill, v.head].map(inches)))
        .collect();
    assert_eq!(
        voids,
        vec![
            (opening_id(1), [10, 46, 0, 80]),
            (opening_id(2), [60, 90, 36, 84])
        ]
    );
    Ok(())
}

#[test]
fn profile_runs_in_the_wall_direction() -> Result<(), GeometryError> {
    let mut doc = free_wall(NegX);
    put_opening(&mut doc, 1, 1, 90, 36, 80, 0);
    let p = wall_profiles(&doc)?
        .remove(&wall_id(1))
        .ok_or(GeometryError::Overflow)?;
    assert_eq!([p.start, p.end].map(inches), [100, 0]);
    assert_eq!(
        p.voids.first().map(|v| [v.start, v.end].map(inches)),
        Some([90, 54])
    );
    Ok(())
}

#[test]
fn profile_heights_follow_storey_base_and_top() -> Result<(), GeometryError> {
    let mut doc = free_wall(PosX);
    if let Some(st) = doc.storeys.get_mut(&uid(8, 0)) {
        st.elevation = sourced(12 * IN);
    }
    if let Some(w) = doc.walls.get_mut(&wall_id(1)) {
        w.base_offset = sourced(-6 * IN);
        w.top = WallTop::Height {
            height: sourced(90 * IN),
        };
    }
    put_opening(&mut doc, 1, 1, 10, 36, 48, 30);
    let p = wall_profiles(&doc)?
        .remove(&wall_id(1))
        .ok_or(GeometryError::Overflow)?;
    assert_eq!([p.base, p.top].map(inches), [6, 96]);
    // The sill is measured from the storey elevation, not the wall base.
    assert_eq!(
        p.voids.first().map(|v| [v.sill, v.head].map(inches)),
        Some([42, 90])
    );
    Ok(())
}

#[test]
fn full_thickness_stretch_stops_at_joins() -> Result<(), GeometryError> {
    // L: wall 1's faces end at x = 102 (outer) and 98 (inner).
    let p = wall_profiles(&l_join())?
        .remove(&wall_id(1))
        .ok_or(GeometryError::Overflow)?;
    assert_eq!(
        [p.start, p.end, p.full_start, p.full_end].map(inches),
        [0, 102, 0, 98]
    );
    // T with the stem through: wall 1 butts at x = 98.
    let p = wall_profiles(&t_join(0))?
        .remove(&wall_id(1))
        .ok_or(GeometryError::Overflow)?;
    assert_eq!(
        [p.start, p.end, p.full_start, p.full_end].map(inches),
        [0, 98, 0, 98]
    );
    Ok(())
}

#[test]
fn an_opening_inside_its_host_is_valid() -> Result<(), GeometryError> {
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 4, 36, 80, 0);
    put_opening(&mut doc, 2, 1, 60, 36, 48, 72);
    assert_eq!(opening_violations(&doc, len(4 * IN))?, vec![]);
    Ok(())
}

#[test]
fn an_opening_outside_its_host_fails_validation() -> Result<(), GeometryError> {
    let v = |doc: &Document| opening_violations(doc, len(4 * IN));
    let one = |opening, problem| vec![OpeningViolation { opening, problem }];
    // Past the end of a free wall.
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 80, 36, 80, 0);
    assert_eq!(
        v(&doc)?,
        one(
            opening_id(1),
            OpeningProblem::TooCloseToEnd {
                clearance: len(-16 * IN)
            }
        )
    );
    // Inside, but within the 4 in jamb distance of the start.
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 2, 36, 80, 0);
    assert_eq!(
        v(&doc)?,
        one(
            opening_id(1),
            OpeningProblem::TooCloseToStart {
                clearance: len(2 * IN)
            }
        )
    );
    // Into the miter of an L: full thickness ends at 98, the opening at 96.
    let mut doc = l_join();
    put_opening(&mut doc, 1, 1, 60, 36, 80, 0);
    assert_eq!(
        v(&doc)?,
        one(
            opening_id(1),
            OpeningProblem::TooCloseToEnd {
                clearance: len(2 * IN)
            }
        )
    );
    // Into the crossing wall at a T: wall 1 butts at 98, the opening ends at 100.
    let mut doc = t_join(0);
    put_opening(&mut doc, 1, 1, 64, 36, 80, 0);
    assert_eq!(
        v(&doc)?,
        one(
            opening_id(1),
            OpeningProblem::TooCloseToEnd {
                clearance: len(-2 * IN)
            }
        )
    );
    // Above the top and below the base.
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 10, 30, 48, 80);
    put_opening(&mut doc, 2, 1, 50, 30, 48, -2);
    assert_eq!(
        v(&doc)?,
        vec![
            OpeningViolation {
                opening: opening_id(1),
                problem: OpeningProblem::AboveTop { by: len(8 * IN) }
            },
            OpeningViolation {
                opening: opening_id(2),
                problem: OpeningProblem::BelowBase { by: len(2 * IN) }
            },
        ]
    );
    // No size.
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 1, 10, 0, 48, 0);
    assert_eq!(
        v(&doc)?,
        one(opening_id(1), OpeningProblem::NonPositiveSize)
    );
    // Unknown host.
    let mut doc = free_wall(PosX);
    put_opening(&mut doc, 1, 9, 10, 30, 48, 0);
    assert_eq!(
        v(&doc),
        Err(GeometryError::UnknownEntity { id: wall_id(9) })
    );
    Ok(())
}
