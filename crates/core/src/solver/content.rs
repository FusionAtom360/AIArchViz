//! The content of a constraint, for ordering them while proposing.

use super::*;

/// What a constraint says, with no constraint id: its references, each as
/// where it is and what it names there, then axis, value and tolerance.
type Content = (Vec<Vec<i128>>, u8, i128, i128);

/// Where `r` is in `doc` and what it names there, with no id.
fn reference_content(doc: &Document, r: &Reference) -> Vec<i128> {
    let nm = |l: Length| i128::from(l.nanometers());
    let node = |id: Uuid| doc.nodes.get(&id).map_or([0, 0], |n| [nm(n.x), nm(n.y)]);
    let wall = |id: Uuid| {
        doc.walls.get(&id).map_or([0; 4], |w| {
            let ([ax, ay], [bx, by]) = (node(w.node_a), node(w.node_b));
            [ax, ay, bx, by]
        })
    };
    let item = |id: Uuid| {
        doc.occurrences
            .get(&id)
            .map_or([0, 0], |o| [nm(o.center.x), nm(o.center.y)])
    };
    match *r {
        Reference::Node { node: id } => [&node(id)[..], &[0]].concat(),
        Reference::Datum { datum } => {
            let at = doc.datums.get(&datum).map_or([0, 0], |d| match d.geometry {
                DatumGeometry::Point { x, y } => [nm(x), nm(y)],
                DatumGeometry::XLine { x } => [nm(x), 0],
                DatumGeometry::YLine { y } => [0, nm(y)],
            });
            [&at[..], &[1]].concat()
        }
        Reference::WallCenter { wall: id } => [&wall(id)[..], &[2]].concat(),
        Reference::WallFace {
            wall: id,
            side,
            boundary,
        } => {
            let side = match side {
                WallSide::Left => 0,
                WallSide::Right => 1,
            };
            [&wall(id)[..], &[3, side, i128::from(boundary)]].concat()
        }
        Reference::OpeningEdge { opening, edge } => {
            let (host, start) = doc
                .openings
                .get(&opening)
                .map_or(([0; 4], 0), |o| (wall(o.host), nm(o.start)));
            let edge = match edge {
                OpeningEdge::Start => 0,
                OpeningEdge::End => 1,
                OpeningEdge::Center => 2,
            };
            [&host[..], &[4, start, edge]].concat()
        }
        Reference::ItemCenter { item: id } => [&item(id)[..], &[5]].concat(),
        Reference::ItemEdge { item: id, side } => [&item(id)[..], &[6, side as i128]].concat(),
    }
}

/// The content of `c`, whose value in force is `value`. A pair stated from
/// the other end reads the same: the references sorted, the value negated.
pub(super) fn content(doc: &Document, c: &Constraint, value: i128) -> Content {
    let axis = |a: Axis| match a {
        Axis::X => 0,
        Axis::Y => 1,
    };
    let pair = |a: &Reference, b: &Reference, on: Axis, tolerance: i128| {
        let (a, b) = (reference_content(doc, a), reference_content(doc, b));
        if b < a {
            (vec![b, a], axis(on), -value, tolerance)
        } else {
            (vec![a, b], axis(on), value, tolerance)
        }
    };
    match &c.kind {
        ConstraintKind::Distance {
            a,
            b,
            axis: on,
            tolerance,
            ..
        } => {
            let tolerance = tolerance.map_or(-1, |t| i128::from(t.nanometers()));
            pair(a, b, *on, tolerance)
        }
        ConstraintKind::Align { a, b, axis: on } => pair(a, b, *on, -1),
        ConstraintKind::Fixed {
            reference,
            axis: on,
            ..
        } => (
            vec![reference_content(doc, reference)],
            axis(*on),
            value,
            -1,
        ),
        ConstraintKind::Equal { .. } | ConstraintKind::MinClearance { .. } => {
            (Vec::new(), 0, value, -1)
        }
        ConstraintKind::Diagonal {
            a, b, tolerance, ..
        } => {
            // The two ends read the same in either order.
            let end = |p: &crate::document::PointRef| {
                vec![reference_content(doc, &p.x), reference_content(doc, &p.y)]
            };
            let (ea, eb) = (end(a), end(b));
            let (first, second) = if eb < ea { (eb, ea) } else { (ea, eb) };
            (
                [first, second].concat(),
                0,
                value,
                tolerance.map_or(-1, |t| i128::from(t.nanometers())),
            )
        }
    }
}
