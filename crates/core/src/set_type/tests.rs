//! T-573: SetOccurrenceType and model variant slots.

use proptest::prelude::*;

use super::*;
use crate::canonical::to_canonical_json;
use crate::command::tests::{cmd, uid};
use crate::command::{Action, apply};
use crate::create::{CreateElementType, PlaceOccurrence};
use crate::document::{
    Authority, DeclaredDimensions, LightKind, Placement, QuarterTurns, Source, Sourced, VariantKind,
};
use crate::fixture_model::Fixture;
use crate::length::Length;
use crate::room_edit::tests::built;
use crate::space::tests::STOREY;
use crate::variant_slot::SetVariantSlot;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * 25_400_000)
}

fn proposed(n: i64) -> Sourced<Length> {
    Sourced {
        value: inches(n),
        source: Source::Proposed,
    }
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
    apply(doc, &cmd(n, action))
}

fn made(n: u8) -> Uuid {
    let c = cmd(n, Action::SetVariantSlot(slot(None, uid(1), &[], None)));
    Uuid::derive(c.idempotency_key, "command", "0")
}

fn text(e: CommandError) -> String {
    e.to_string()
}

/// A box type `name`, `w` by `d` inches.
fn a_type(doc: &Document, n: u8, name: &str, w: i64, d: i64) -> Result<(Document, Uuid), String> {
    let action = Action::CreateElementType(CreateElementType {
        name: name.into(),
        declared_dimensions: DeclaredDimensions {
            width: inches(w),
            depth: inches(d),
            height: inches(40),
            authority: Authority::UserStatedExact,
        },
        fidelity: None,
        properties: Default::default(),
        source: "test".into(),
        license: "n/a".into(),
    });
    Ok((run(doc, n, action).map_err(text)?, made(n)))
}

/// The type of a catalog fixture.
fn a_fixture(doc: &Document, n: u8, fixture: Fixture) -> Result<(Document, Uuid), String> {
    let t = fixture
        .element_type("fixture", Authority::ProposedDefault)
        .map_err(|e| e.to_string())?;
    let action = Action::CreateElementType(CreateElementType {
        name: t.name,
        declared_dimensions: t.declared_dimensions,
        fidelity: Some(t.fidelity),
        properties: t.properties,
        source: t.source,
        license: t.license,
    });
    Ok((run(doc, n, action).map_err(text)?, made(n)))
}

fn place(
    doc: &Document,
    n: u8,
    element_type: Uuid,
    ceiling: bool,
) -> Result<(Document, Uuid), String> {
    let placement = if ceiling {
        Placement::CeilingMounted {
            x: proposed(60),
            y: proposed(48),
            rotation: Default::default(),
        }
    } else {
        Placement::Floor {
            x: proposed(60),
            y: proposed(48),
            rotation: QuarterTurns::new(0).ok_or("turns")?,
            elevation: proposed(0),
        }
    };
    let action = Action::PlaceOccurrence(PlaceOccurrence {
        storey: STOREY,
        element_type,
        placement,
        clearance: None,
        fixed: false,
        overlap_allowed: false,
        light: None,
    });
    Ok((run(doc, n, action).map_err(text)?, made(n)))
}

fn change(occurrence: Uuid, element_type: Uuid) -> Action {
    Action::SetOccurrenceType(SetOccurrenceType {
        occurrence,
        element_type,
    })
}

fn slot(
    slot: Option<Uuid>,
    owner: Uuid,
    options: &[Uuid],
    selected: Option<Uuid>,
) -> SetVariantSlot {
    SetVariantSlot {
        slot,
        kind: VariantKind::Model,
        face: None,
        owner,
        options: options.to_vec(),
        selected,
    }
}

fn offer(owner: Uuid, options: &[Uuid], selected: Uuid) -> Action {
    Action::SetVariantSlot(slot(None, owner, options, Some(selected)))
}

/// A room with a 24 x 20 item of type A, and types B (same footprint) and C
/// (30 x 20).
fn setup() -> Result<(Document, Uuid, [Uuid; 3]), String> {
    let (h, ..) = built()?;
    let doc = h.document().clone();
    let (doc, a) = a_type(&doc, 1, "A", 24, 20)?;
    let (doc, b) = a_type(&doc, 2, "B", 24, 20)?;
    let (doc, c) = a_type(&doc, 3, "C", 30, 20)?;
    let (doc, item) = place(&doc, 4, a, false)?;
    Ok((doc, item, [a, b, c]))
}

#[test]
fn set_type_changes_only_the_type() -> Result<(), String> {
    let (doc, item, [_, _, c]) = setup()?;
    let after = run(&doc, 10, change(item, c)).map_err(text)?;
    let mut want = doc.clone();
    want.occurrences.get_mut(&item).ok_or("item")?.element_type = c;
    assert_eq!(to_canonical_json(&after), to_canonical_json(&want));
    Ok(())
}

#[test]
fn set_type_refuses_what_it_cannot_do() -> Result<(), String> {
    let (doc, item, [a, b, _]) = setup()?;
    assert!(run(&doc, 10, change(item, a)).is_err(), "the same type");
    assert_eq!(
        run(&doc, 10, change(item, uid(99))).err(),
        Some(CommandError::UnknownEntity(uid(99)))
    );
    assert_eq!(
        run(&doc, 10, change(uid(98), b)).err(),
        Some(CommandError::UnknownEntity(uid(98)))
    );
    let offered = run(&doc, 10, offer(item, &[a, b], a)).map_err(text)?;
    let why = run(&offered, 11, change(item, b)).map_err(text).err();
    assert!(why.is_some_and(|w| w.contains("model variants")));
    Ok(())
}

#[test]
fn set_type_to_a_fixture_takes_its_light_and_keeps_what_was_stated() -> Result<(), String> {
    let (h, ..) = built()?;
    let doc = h.document().clone();
    let can = Fixture::can_light(inches(6)).map_err(|e| e.to_string())?;
    let small = Fixture::can_light(inches(4)).map_err(|e| e.to_string())?;
    let strip = Fixture::fluorescent(2, inches(48), inches(0)).map_err(|e| e.to_string())?;
    let (doc, can_type) = a_fixture(&doc, 1, can)?;
    let (doc, small_type) = a_fixture(&doc, 2, small)?;
    let (doc, strip_type) = a_fixture(&doc, 3, strip)?;
    let (doc, item) = place(&doc, 4, can_type, true)?;
    // A ceiling item becomes lit.
    let lit = run(&doc, 10, change(item, small_type)).map_err(text)?;
    assert_eq!(lit.occurrences[&item].light, Some(small.default_light()));
    let mut stated = lit.clone();
    let light = stated
        .occurrences
        .get_mut(&item)
        .and_then(|o| o.light.as_mut())
        .ok_or("light")?;
    light.kelvin = Sourced {
        value: 5000,
        source: Source::UserStated,
    };
    let after = run(&stated, 11, change(item, strip_type)).map_err(text)?;
    let got = after.occurrences[&item].light.clone().ok_or("light")?;
    assert_eq!(got.kind, LightKind::Rect);
    assert_eq!(got.cone, None);
    assert_eq!(got.kelvin.value, 5000);
    assert_eq!(got.lumens, strip.default_light().lumens);
    Ok(())
}

#[test]
fn a_model_slot_is_made_selected_replaced_and_removed() -> Result<(), String> {
    let (doc, item, [a, b, _]) = setup()?;
    let offered = run(&doc, 10, offer(item, &[a, b], a)).map_err(text)?;
    let id = made(10);
    let got = offered.variant_slots.get(&id).ok_or("no slot")?;
    assert_eq!(
        (got.kind, got.owner, got.selected),
        (VariantKind::Model, item, a)
    );
    let replaced = run(
        &offered,
        11,
        Action::SetVariantSlot(slot(Some(id), item, &[a, b], Some(b))),
    )
    .map_err(text)?;
    assert_eq!(replaced.variant_slots[&id].selected, b);
    let gone = run(
        &offered,
        12,
        Action::SetVariantSlot(slot(Some(id), item, &[], None)),
    )
    .map_err(text)?;
    assert_eq!(to_canonical_json(&gone), to_canonical_json(&doc));
    Ok(())
}

/// T-573 Done when: a mismatching variant is refused with the reason.
#[test]
fn a_variant_with_another_footprint_is_refused_with_the_reason() -> Result<(), String> {
    let (doc, item, [a, b, c]) = setup()?;
    let why = run(&doc, 10, offer(item, &[a, c], a))
        .map_err(text)
        .err()
        .ok_or("accepted")?;
    assert!(why.contains("\"C\""), "{why}");
    assert!(why.contains("2'-6\"") && why.contains("2'-0\""), "{why}");
    assert!(why.contains("2%"), "{why}");
    // The item's own type has to be one of them, two at least, and one slot.
    assert!(run(&doc, 11, offer(item, &[b, c], b)).is_err());
    assert!(run(&doc, 12, offer(item, &[a], a)).is_err());
    assert!(run(&doc, 13, offer(item, &[a, a], a)).is_err());
    assert!(run(&doc, 14, offer(item, &[a, b], c)).is_err());
    assert!(run(&doc, 15, offer(uid(99), &[a, b], a)).is_err());
    assert!(run(&doc, 16, offer(item, &[a, uid(99)], a)).is_err());
    let once = run(&doc, 17, offer(item, &[a, b], a)).map_err(text)?;
    assert!(run(&once, 18, offer(item, &[a, b], a)).is_err());
    Ok(())
}

proptest! {
    /// Whatever is asked: no model slot ever holds an option whose footprint
    /// differs, and a changed type never leaves a slot without the item's own.
    #[test]
    fn model_slots_stay_valid(
        steps in prop::collection::vec(
            (any::<bool>(), 0usize..3, 0usize..3),
            1..8,
        )
    ) {
        let (mut doc, item, types) = setup().map_err(TestCaseError::fail)?;
        for (n, (retype, x, y)) in (100u8..).zip(steps) {
            let action = if retype {
                change(item, types[x])
            } else {
                offer(item, &[types[x], types[y]], types[x])
            };
            if let Ok(next) = run(&doc, n, action) {
                doc = next;
            }
            prop_assert!(crate::asset::model_slot_problems(&doc).is_empty());
            let own = doc.occurrences[&item].element_type;
            for s in doc.variant_slots.values().filter(|s| s.kind == VariantKind::Model) {
                prop_assert!(s.options.contains(&own));
            }
        }
    }
}
