//! The rows of T-573's and T-585's commands, with the second element type
//! the first needs.

use super::*;
use crate::set_type::SetOccurrenceType;
use crate::surface::SetSurfaceMaterial;

const PRESS_TYPE: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9]);

pub(super) fn second_type(doc: &mut Document) {
    let Some(mut press) = doc.element_types.get(&SAW_TYPE).cloned() else {
        return;
    };
    press.name = "Press".into();
    doc.element_types.insert(PRESS_TYPE, press);
}

pub(super) fn table_d() -> Vec<(Action, &'static str)> {
    vec![
        (
            Action::SetOccurrenceType(SetOccurrenceType {
                occurrence: SAW,
                element_type: PRESS_TYPE,
            }),
            r#"Change EQ-001 from type "Band saw" to type "Press""#,
        ),
        (
            Action::SetSurfaceMaterial(SetSurfaceMaterial {
                surface: FLOOR,
                material: Some(OAK),
            }),
            r#"Set the floor finish of the slab on storey "Ground" to material "Oak" (was none)"#,
        ),
        (
            Action::SetSurfaceMaterial(SetSurfaceMaterial {
                surface: LID,
                material: None,
            }),
            r#"Set the ceiling finish of the ceiling on storey "Ground" to none (was none)"#,
        ),
    ]
}
