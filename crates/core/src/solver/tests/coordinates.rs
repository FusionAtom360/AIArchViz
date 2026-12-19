//! T-508: many reference coordinates from one solve.

use super::*;
use crate::solver::{reference_coordinate, reference_coordinates};

fn l_shape_anchored() -> Document {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(&mut doc, 2, fixed(node(1), Axis::Y, 0), Source::UserStated);
    add(
        &mut doc,
        3,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        4,
        dist(node(2), node(3), Axis::Y, 8 * FT),
        Source::UserStated,
    );
    doc
}

/// The batch gives, for every pair and in order, what one call per pair
/// gives, and an unresolvable reference fails the whole batch.
#[test]
fn many_coordinates_equal_one_call_each() -> Result<(), SolveError> {
    let doc = l_shape_anchored();
    let pairs = [
        (node(1), Axis::X),
        (node(2), Axis::X),
        (node(2), Axis::Y),
        (node(3), Axis::Y),
        (node(3), Axis::X),
    ];
    let many = reference_coordinates(&doc, &pairs)?;
    assert_eq!(many.len(), pairs.len());
    for ((reference, axis), got) in pairs.iter().zip(&many) {
        assert_eq!(*got, reference_coordinate(&doc, reference, *axis)?);
    }
    assert_eq!(many[1], len(10 * FT));
    assert_eq!(many[3], len(8 * FT));
    assert_eq!(reference_coordinates(&doc, &[])?, Vec::new());
    let missing = Reference::Node { node: node_id(99) };
    assert!(reference_coordinates(&doc, &[(node(1), Axis::X), (missing, Axis::X)]).is_err());
    Ok(())
}
