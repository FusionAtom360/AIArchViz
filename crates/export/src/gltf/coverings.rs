//! The solids of coverings, for the app's 3D view (T-506b; Q-137 (b)).
//!
//! Coverings are not exported yet, so they are not in `elements`, the GLB or
//! the Scene Package; only the viewer asks for these.

use super::encode::to_solids;
use super::*;
use archviz_core::{CoveringHost, WallSide};

/// One solid of kind `covering` per covering, in id order: a wall covering
/// is a box on its face (along extent from start to end, standing out by
/// its thickness away from the wall), a floor finish the slab's outline over
/// the slab's top. A covering with no volume has no solid.
pub fn covering_solids(doc: &Document) -> Result<Vec<Solid>, GltfError> {
    let mut elements = Vec::new();
    for (id, c) in &doc.coverings {
        let bottom = i128::from(c.bottom.nanometers());
        let top = bottom + i128::from(c.height.nanometers());
        let thickness = i128::from(c.thickness.nanometers());
        let plan: Vec<P2> = match c.host {
            CoveringHost::Wall {
                wall,
                side,
                face,
                start,
                end,
            } => {
                let Some(w) = doc.walls.get(&wall) else {
                    continue;
                };
                let left_is_high = matches!(w.direction, Direction::PosX | Direction::NegY);
                let outward = if left_is_high == (side == WallSide::Left) {
                    1
                } else {
                    -1
                };
                let face = i128::from(face.nanometers());
                let (a, b) = (
                    face.min(face + outward * thickness),
                    face.max(face + outward * thickness),
                );
                let (s, e) = (i128::from(start.nanometers()), i128::from(end.nanometers()));
                match w.direction {
                    Direction::PosX | Direction::NegX => rect(s, a, e, b),
                    Direction::PosY | Direction::NegY => rect(a, s, b, e),
                }
            }
            CoveringHost::Slab { slab } => {
                let Some(s) = doc.slabs.get(&slab) else {
                    continue;
                };
                let outline = boundary_outline(doc, &s.boundary).map_err(GltfError::Space)?;
                outline.iter().map(p2).collect()
            }
        };
        let mut e = Element::new(*id, "covering", format!("covering {id}"));
        e.solid(&plan, bottom, top);
        elements.push(e);
    }
    to_solids(elements)
}
