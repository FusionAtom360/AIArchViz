use super::*;

// ---- Model variant slots ----

/// The base document's 48 x 24 in bench type owns a Model slot with an
/// option of its own footprint and one of `option_dims`.
fn slot_doc(option_dims: (i64, i64)) -> (Document, Uuid) {
    let mut doc = base();
    let owner_type = BOX;
    let option_type = uid(2);
    doc.element_types.insert(
        option_type,
        proxy_box(
            "Bench B",
            len(option_dims.0),
            len(option_dims.1),
            len(30 * IN),
            Authority::UserStatedExact,
        ),
    );
    let slot = uid(3);
    doc.variant_slots.insert(
        slot,
        VariantSlot {
            owner: owner_type,
            kind: VariantKind::Model,
            face: None,
            options: vec![owner_type, option_type],
            selected: owner_type,
        },
    );
    (doc, slot)
}

#[test]
fn a_model_slot_whose_options_share_the_footprint_has_no_problem() {
    let (doc, _) = slot_doc((48 * IN, 24 * IN));
    assert_eq!(model_slot_problems(&doc), vec![]);
}

#[test]
fn a_model_option_with_another_footprint_is_a_problem() {
    let (doc, slot) = slot_doc((60 * IN, 24 * IN));
    assert_eq!(
        model_slot_problems(&doc),
        vec![SlotProblem::Footprint {
            slot,
            option: opt(),
            mismatch: FootprintMismatch {
                axis: FootprintAxis::Width,
                owner: len(48 * IN),
                variant: len(60 * IN),
            },
        }]
    );
}

#[test]
fn an_occurrence_owner_is_measured_by_its_type() {
    let (mut doc, slot) = slot_doc((60 * IN, 24 * IN));
    let occ = put(&mut doc, 1, floor(60, 60, 0), (60, 60));
    if let Some(s) = doc.variant_slots.get_mut(&slot) {
        s.owner = occ;
    }
    assert_eq!(model_slot_problems(&doc).len(), 1);
}

#[test]
fn unknown_owners_and_options_are_problems_and_other_kinds_are_ignored() {
    let (mut doc, slot) = slot_doc((48 * IN, 24 * IN));
    if let Some(s) = doc.variant_slots.get_mut(&slot) {
        s.options.push(uid(77));
    }
    assert_eq!(
        model_slot_problems(&doc),
        vec![SlotProblem::UnknownOption {
            slot,
            option: uid(77)
        }]
    );
    if let Some(s) = doc.variant_slots.get_mut(&slot) {
        s.owner = uid(88);
    }
    assert_eq!(
        model_slot_problems(&doc),
        vec![SlotProblem::UnknownOwner {
            slot,
            owner: uid(88)
        }]
    );
    if let Some(s) = doc.variant_slots.get_mut(&slot) {
        s.kind = VariantKind::Material;
    }
    assert_eq!(model_slot_problems(&doc), vec![]);
}
