//! The procedural model of a styled door or window, placed in its wall
//! (spec 10.1, T-554). The whole-model exports draw its faces; the Scene
//! Package writes the model itself and places it by translation and rotation.

use archviz_core::{
    Direction, Document, OpeningGenerator, OpeningInput, OpeningModel, OpeningModelError,
    OpeningStyle, Reason, RequiredParameter, Unit, Uuid, barn_without_rail, opening_model,
};

use super::{Element, GltfError, P3};

/// An opening model and where it stands.
pub(crate) struct PlacedOpening {
    pub(crate) model: OpeningModel,
    /// The model's origin in world nanometers: the middle of the opening, at
    /// the wall's mid-thickness, on the sill.
    pub(crate) at: P3,
    /// Quarter turns counterclockwise, so local +x runs from node_a to
    /// node_b.
    pub(crate) turns: u8,
    /// The Proposed item of a barn door drawn without its rail.
    unrailed: Option<RequiredParameter>,
}

/// The Proposed items of the doors among `elements` drawn without their
/// rail, in element order.
pub(crate) fn rail_items(elements: &[Element]) -> Vec<RequiredParameter> {
    elements
        .iter()
        .filter_map(|e| e.opening.as_ref()?.unrailed.clone())
        .collect()
}

/// [`rail_items`] of `document`'s elements: what an export that draws the
/// opening models lists besides the Proposed values.
pub fn unrailed_doors(document: &Document) -> Result<Vec<RequiredParameter>, GltfError> {
    let barn = |o: &archviz_core::Opening| matches!(o.style, Some(OpeningStyle::Barn { .. }));
    if !document.openings.values().any(barn) {
        return Ok(Vec::new());
    }
    Ok(rail_items(&super::encode::elements(document)?))
}

fn unrailed_item(door: Uuid, why: OpeningModelError) -> RequiredParameter {
    RequiredParameter {
        collection: "openings".to_string(),
        entity: door,
        label: None,
        field: "/style".to_string(),
        reason: Reason::DrawnWithoutRail,
        proposed: None,
        proposed_display: Some(format!("drawn without its rail: {why}")),
        unit: Unit::None,
        alternatives: Vec::new(),
    }
}

/// Where an opening is in its wall, in world nanometers.
pub(super) struct Void {
    pub(super) direction: Direction,
    /// The void's lesser and greater coordinate along the wall's axis.
    pub(super) along: (i128, i128),
    /// The wall's lesser and greater coordinate across it.
    pub(super) across: (i128, i128),
    pub(super) sill: i128,
}

/// The model of opening `id` in `void`, or None when it has no style or
/// `table` has no generator for it.
pub(super) fn place(
    doc: &Document,
    table: &[OpeningGenerator],
    id: Uuid,
    void: &Void,
) -> Result<Option<PlacedOpening>, GltfError> {
    let Some(o) = doc.openings.get(&id) else {
        return Ok(None);
    };
    let Some(style) = &o.style else {
        return Ok(None);
    };
    let thickness = i64::try_from(void.across.1 - void.across.0)
        .map(archviz_core::Length::from_nanometers)
        .map_err(|_| GltfError::Overflow)?;
    let input = OpeningInput {
        document: doc,
        id,
        width: o.width.value,
        height: o.height.value,
        sill: o.sill.value,
        wall_thickness: thickness,
        style,
    };
    let Some(model) = opening_model(table, &input) else {
        return Ok(None);
    };
    let (model, unrailed) = match model {
        // No room to slide does not stop the export: the leaf is drawn.
        Err(why @ OpeningModelError::NoRoomForRail { .. }) => {
            (barn_without_rail(&input), Some(unrailed_item(id, why)))
        }
        model => (model, None),
    };
    let model = model.map_err(|e| GltfError::OpeningModel(id, e))?;
    // An odd width puts the extra nanometer toward node_b.
    let half = i128::from(o.width.value.nanometers()) / 2;
    let (lo, hi) = void.along;
    let across = void.across.0 + (void.across.1 - void.across.0) / 2;
    let (turns, x, y) = match void.direction {
        Direction::PosX => (0, lo + half, across),
        Direction::PosY => (1, across, lo + half),
        Direction::NegX => (2, hi - half, across),
        Direction::NegY => (3, across, hi - half),
    };
    Ok(Some(PlacedOpening {
        model,
        at: [x, y, void.sill],
        turns,
        unrailed,
    }))
}

impl PlacedOpening {
    /// Every face of the model in world nanometers.
    pub(super) fn faces(&self) -> Vec<Vec<P3>> {
        let [cx, cy, cz] = self.at;
        self.model
            .slots
            .iter()
            .flat_map(|s| s.solids.iter().flatten())
            .map(|face| {
                face.iter()
                    .map(|p| {
                        let [x, y, z] = p.map(|l| i128::from(l.nanometers()));
                        let (x, y) = match self.turns {
                            0 => (x, y),
                            1 => (-y, x),
                            2 => (-x, -y),
                            _ => (y, -x),
                        };
                        [cx + x, cy + y, cz + z]
                    })
                    .collect()
            })
            .collect()
    }
}
