//! The six panel leaf: two columns and three rows of panels between stiles, a
//! mullion and four rails. On each face a panel's moulding slopes into a deep
//! recess and a bevelled field comes back up from it (DEC-497).

use crate::defaults::doors::*;
use crate::opening_model::shapes::loft;
use crate::opening_model::{ModelSolid, OpeningModelError, block};

/// The flat left on the recess floor under a moulding's thin edge: 1/16 in.
const FOOT: i64 = 1_587_500;

/// The bottom and middle rows share the height the rails and the top row
/// leave.
pub(super) fn six_panel(
    x: [i64; 2],
    y: [i64; 2],
    z: [i64; 2],
) -> Result<Vec<ModelSolid>, OpeningModelError> {
    let stile = STILE_WIDTH.nanometers();
    let bottom = BOTTOM_RAIL.nanometers();
    let lock = LOCK_RAIL.nanometers();
    let frieze = FRIEZE_RAIL.nanometers();
    let top = TOP_RAIL.nanometers();
    let top_panel = TOP_PANEL_HEIGHT.nanometers();
    // The two panels of a row are equally wide; the mullion takes any odd
    // nanometer.
    let inner = [x[0] + stile, x[1] - stile];
    let panel = (inner[1] - inner[0] - MULLION_WIDTH.nanometers()) / 2;
    let rest = z[1] - z[0] - bottom - lock - frieze - top - top_panel;
    let recess = PANEL_RECESS.nanometers();
    // No panel is narrower or lower than the recess: less is a sliver.
    if panel < recess || rest < 2 * recess {
        return Err(OpeningModelError::DoesNotFit(
            "the door is too small for six panels",
        ));
    }
    let mullion = [inner[0] + panel, inner[1] - panel];

    let mut solids = vec![block([x[0], inner[0]], y, z), block([inner[1], x[1]], y, z)];
    let mut at = z[0];
    for (rail, row) in [
        (bottom, rest / 2),
        (lock, rest - rest / 2),
        (frieze, top_panel),
    ] {
        solids.push(block(inner, y, [at, at + rail]));
        at += rail;
        solids.push(block(mullion, y, [at, at + row]));
        for side in [[inner[0], mullion[0]], [mullion[1], inner[1]]] {
            opening(side, y, [at, at + row], &mut solids);
        }
        at += row;
    }
    solids.push(block(inner, y, [at, z[1]]));
    Ok(solids)
}

/// The corners of the rectangle `x` by `z`, `inset` in from its edges.
fn ring(x: [i64; 2], z: [i64; 2], inset: i64) -> [[i64; 2]; 4] {
    let ([x0, x1], [z0, z1]) = ([x[0] + inset, x[1] - inset], [z[0] + inset, z[1] - inset]);
    [[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}

/// The four sides of a ring, each from one corner to the next.
fn edges([a, b, c, d]: [[i64; 2]; 4]) -> [[[i64; 2]; 2]; 4] {
    [[a, b], [b, c], [c, d], [d, a]]
}

/// One panel: the thin board between the two recesses, and on each face the
/// moulding around it and the raised field. An opening too small for those
/// keeps a plain recess.
fn opening(x: [i64; 2], y: [i64; 2], z: [i64; 2], solids: &mut Vec<ModelSolid>) {
    let recess = PANEL_RECESS.nanometers();
    solids.push(block(x, [y[0] + recess, y[1] - recess], z));
    let width = MOULDING_WIDTH.nanometers();
    let flat = PANEL_FLAT.nanometers();
    let bevel = FIELD_BEVEL.nanometers();
    let least = 2 * (width + flat + bevel);
    if x[1] - x[0] <= least || z[1] - z[0] <= least {
        return;
    }
    // The face and the way into the door from it.
    for (face, inward) in [(y[0], 1), (y[1], -1)] {
        let floor = face + inward * recess;
        let at = |[x, z]: [i64; 2], depth: i64| [x, face + inward * depth, z];
        let thin = recess - FOOT;
        for (outer, inner) in edges(ring(x, z, 0))
            .into_iter()
            .zip(edges(ring(x, z, width)))
        {
            let ([a, b], [d, c]) = (outer, inner);
            let base = [a, b, c, d].map(|[x, z]| [x, floor, z]);
            let top = [at(a, 0), at(b, 0), at(c, thin), at(d, thin)];
            solids.push(loft(&base, &top));
        }
        let setback = FIELD_SETBACK.nanometers();
        let base = ring(x, z, width + flat).map(|[x, z]| [x, floor, z]);
        let top = ring(x, z, width + flat + bevel).map(|p| at(p, setback));
        solids.push(loft(&base, &top));
    }
}
