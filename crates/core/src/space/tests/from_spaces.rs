//! Boundaries built from several spaces, and area properties.

use super::*;

/// DEC-5: a slab from one space reaches its walls' exterior faces.
#[test]
fn from_spaces_reaches_the_walls_far_faces() -> Result<(), SpaceError> {
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[SPACE]))?,
        vec![p(-2, -2), p(242, -2), p(242, 146), p(-2, 146)]
    );
    // An L: the corners at the step are filled too.
    let l = room(
        &[(0, 0), (240, 0), (240, 96), (120, 96), (120, 192), (0, 192)],
        (60, 150),
    );
    assert_eq!(
        boundary_outline(&l, &from_spaces(&[SPACE]))?,
        vec![
            p(-2, -2),
            p(242, -2),
            p(242, 98),
            p(122, 98),
            p(122, 194),
            p(-2, 194)
        ]
    );
    Ok(())
}

/// DEC-5: listed spaces join across the walls between them; an unlisted
/// neighbour's shared wall is included out to its far face only.
#[test]
fn from_spaces_joins_rooms_across_interior_walls() -> Result<(), SpaceError> {
    let mut doc = two_rooms();
    let east = uid(11, 1);
    let mut second = doc
        .spaces
        .get(&SPACE)
        .cloned()
        .ok_or(SpaceError::Open { space: SPACE })?;
    second.seed = p(150, 40);
    doc.spaces.insert(east, second);
    assert_eq!(
        space_boundary(&doc, SPACE)?,
        vec![p(2, 2), p(98, 2), p(98, 78), p(2, 78)]
    );
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[SPACE, east]))?,
        vec![p(-2, -2), p(202, -2), p(202, 82), p(-2, 82)]
    );
    // The west room alone: out to the interior wall's east face at 102.
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[SPACE]))?,
        vec![p(-2, -2), p(102, -2), p(102, 82), p(-2, 82)]
    );
    // Order and repeats do not matter.
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[east, SPACE, east]))?,
        boundary_outline(&doc, &from_spaces(&[SPACE, east]))?
    );
    Ok(())
}

#[test]
fn from_spaces_errors() {
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[])),
        Err(SpaceError::NoSpaces)
    );
    assert_eq!(
        boundary_outline(&doc, &from_spaces(&[SPACE, uid(11, 7)])),
        Err(SpaceError::UnknownEntity { id: uid(11, 7) })
    );
    let mut other = doc.clone();
    if let Some(s) = other.spaces.get_mut(&SPACE) {
        s.seed = p(500, 500);
    }
    assert_eq!(
        boundary_outline(&other, &from_spaces(&[SPACE])),
        Err(SpaceError::Open { space: SPACE })
    );
}

proptest! {
    /// A rectangle given from any vertex, in either direction, is the
    /// same canonical polygon with the exact area.
    #[test]
    fn rectangles_normalize(x in -1000i64..1000, y in -1000i64..1000, w in 1i64..500, h in 1i64..500, start in 0usize..4, reverse in any::<bool>()) {
        let mut v = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        if reverse {
            v.reverse();
        }
        v.rotate_left(start);
        let got = check_polygon(&pts(&v));
        prop_assert_eq!(got.clone(), Ok(pts(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])));
        prop_assert_eq!(got.map(|g| polygon_area(&g)), Ok(Ok(i128::from(w) * i128::from(h) * SQIN)));
    }

    /// A room built from four walls has exactly the interior area.
    #[test]
    fn rectangular_rooms_have_exact_area(w in 10i64..600, h in 10i64..600) {
        let doc = room(&[(0, 0), (w, 0), (w, h), (0, h)], (w / 2, h / 2));
        let b = space_boundary(&doc, SPACE);
        prop_assert_eq!(b.map(|b| polygon_area(&b)), Ok(Ok(i128::from(w - 4) * i128::from(h - 4) * SQIN)));
    }
}
