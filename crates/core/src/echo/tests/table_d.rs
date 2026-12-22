//! The row of T-573's command, with the second element type it needs.

use super::*;
use crate::set_type::SetOccurrenceType;

const PRESS_TYPE: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9]);

pub(super) fn second_type(doc: &mut Document) {
    let Some(mut press) = doc.element_types.get(&SAW_TYPE).cloned() else {
        return;
    };
    press.name = "Press".into();
    doc.element_types.insert(PRESS_TYPE, press);
}

pub(super) fn table_d() -> Vec<(Action, &'static str)> {
    vec![(
        Action::SetOccurrenceType(SetOccurrenceType {
            occurrence: SAW,
            element_type: PRESS_TYPE,
        }),
        r#"Change EQ-001 from type "Band saw" to type "Press""#,
    )]
}
