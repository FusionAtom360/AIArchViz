//! The colors an opening's own parts have in the 3D view: the catalog
//! materials the exports give a styled window's slots (T-623), and the
//! material a door was given (T-627).

use archviz_core::{
    Document, OpeningKind, OpeningMaterial, opening_slot_material, opening_slot_material_id,
};
use archviz_export::Solid;

/// The color of each triangle of `solid`. None draws the kind's color: glass,
/// a door's parts that were given no material, and everything that is not an
/// opening with a style.
pub(super) fn own_colors(doc: &Document, solid: &Solid) -> Vec<Option<[u8; 3]>> {
    let opening = doc.openings.get(&solid.id);
    let style = opening
        .filter(|_| solid.kind == "window")
        .and_then(|o| o.style.as_ref());
    // The color of the door material that was picked, if one was.
    let door = opening
        .filter(|o| o.kind == OpeningKind::Door)
        .and_then(|o| {
            let id = o.material?;
            let finish = OpeningMaterial::of_id(id).map(|f| f.material());
            let own = doc.materials.get(&id);
            let color = own.or(finish.as_ref())?.proxy.base_color;
            Some((o, id, color))
        });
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
                .map(|m| m.proxy.base_color)
                .or_else(|| {
                    let (o, id, color) = door?;
                    let slot = solid.slots.get(i)?;
                    (opening_slot_material_id(o, slot) == Some(id)).then_some(color)
                });
            std::iter::repeat_n(color, face.triangles.len())
        })
        .collect()
}
