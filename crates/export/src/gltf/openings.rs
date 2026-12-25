//! The procedural model of a styled door or window, placed in its wall
//! (spec 10.1, T-554). The whole-model exports draw its faces; the Scene
//! Package writes the model itself and places it by translation and rotation.
//! Core says whether the style can be built (T-651).

use archviz_core::{
    Direction, Document, Length, OpeningFit, OpeningGenerator, OpeningInput, OpeningModel,
    OpeningParts, Point, Reason, RequiredParameter, Unit, Uuid, describe_opening, opening_fit,
    opening_parts,
};

use super::{Element, GltfError, P3};

/// An opening model and where it stands.
pub(crate) struct PlacedOpening {
    pub(crate) model: OpeningModel,
    /// Its fixed part and leaves, for a door that opens (T-626).
    pub(crate) parts: Option<OpeningParts>,
    /// The model's origin in world nanometers: the middle of the opening, at
    /// the wall's mid-thickness, on the sill.
    pub(crate) at: P3,
    /// Quarter turns counterclockwise, so local +x runs from node_a to
    /// node_b.
    pub(crate) turns: u8,
}

/// The Proposed items of the doors and windows among `elements` that are not
/// drawn as their style says, in element order.
pub(crate) fn opening_notes(elements: &[Element]) -> Vec<RequiredParameter> {
    elements.iter().filter_map(|e| e.note.clone()).collect()
}

/// [`opening_notes`] of `document`'s elements: what an export that draws the
/// opening models lists besides the Proposed values.
pub fn opening_items(document: &Document) -> Result<Vec<RequiredParameter>, GltfError> {
    if document.openings.values().all(|o| o.style.is_none()) {
        return Ok(Vec::new());
    }
    Ok(opening_notes(&super::encode::elements(document)?))
}

fn item(opening: Uuid, label: Option<String>, reason: Reason, shown: String) -> RequiredParameter {
    RequiredParameter {
        collection: "openings".to_string(),
        entity: opening,
        label,
        field: "/style".to_string(),
        reason,
        proposed: None,
        proposed_display: Some(shown),
        unit: Unit::None,
        alternatives: Vec::new(),
    }
}

/// Where an opening is in its wall, in world nanometers.
pub(super) struct Void<'a> {
    pub(super) direction: Direction,
    /// The void's lesser and greater coordinate along the wall's axis.
    pub(super) along: (i128, i128),
    /// The wall's lesser and greater coordinate across it.
    pub(super) across: (i128, i128),
    pub(super) sill: i128,
    /// The host wall's footprint.
    pub(super) footprint: &'a [Point],
}

/// How an opening is drawn: its model, or None for the flat leaf or single
/// pane, and the Proposed item that says why it is not its style's.
type Drawn = (Option<PlacedOpening>, Option<RequiredParameter>);

/// How opening `id` in `void` is drawn. It has no model when it has no style,
/// `table` has no generator for it, or the style cannot be built at its size.
pub(super) fn place(doc: &Document, table: &[OpeningGenerator], id: Uuid, void: &Void) -> Drawn {
    let Some(o) = doc.openings.get(&id) else {
        return (None, None);
    };
    let (model, note) = match opening_fit(table, doc, id, void.footprint) {
        None => return (None, None),
        Some(OpeningFit::Model(model)) => (model, None),
        Some(OpeningFit::Unrailed(model, why)) => {
            let shown = format!("drawn without its rail: {why}");
            (model, Some(item(id, None, Reason::DrawnWithoutRail, shown)))
        }
        Some(OpeningFit::Plain(why)) => {
            let label = Some(describe_opening(doc, id));
            let shown = format!("drawn plain: {why}");
            return (None, Some(item(id, label, Reason::DrawnPlain, shown)));
        }
    };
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
    let thickness = i64::try_from(void.across.1 - void.across.0).unwrap_or(i64::MAX);
    let parts = o.style.as_ref().and_then(|style| {
        let input = OpeningInput {
            document: doc,
            id,
            width: o.width.value,
            height: o.height.value,
            sill: o.sill.value,
            wall_thickness: Length::from_nanometers(thickness),
            style,
        };
        opening_parts(&input, &model)
    });
    let placed = PlacedOpening {
        model,
        parts,
        at: [x, y, void.sill],
        turns,
    };
    (Some(placed), note)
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
