//! The colors a styled window's own parts have in the 3D view (T-623): the
//! catalog materials the exports give its slots.

use archviz_core::{Document, opening_slot_material};
use archviz_export::Solid;

/// The color of each triangle of `solid`. None draws the kind's color: glass,
/// and everything that is not a styled window.
pub(super) fn own_colors(doc: &Document, solid: &Solid) -> Vec<Option<[u8; 3]>> {
    let style = doc
        .openings
        .get(&solid.id)
        .filter(|_| solid.kind == "window")
        .and_then(|o| o.style.as_ref());
    solid
        .faces
        .iter()
        .enumerate()
        .flat_map(|(i, face)| {
            let color = style
                .zip(solid.slots.get(i))
                .and_then(|(style, slot)| opening_slot_material(style, slot))
                .map(|m| m.material())
                .filter(|m| m.transparency.is_none())
                .map(|m| m.proxy.base_color);
            std::iter::repeat_n(color, face.triangles.len())
        })
        .collect()
}
