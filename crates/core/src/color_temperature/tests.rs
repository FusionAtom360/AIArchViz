use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::command::tests::{cmd, uid};
use crate::command::{Action, CommandError, SetVariantSelection, apply};
use crate::defaults::fixtures::COLOR_TEMPERATURES;
use crate::delete::{DeleteEntity, EntitySet};
use crate::document::{
    Clearance, Document, Feature, Light, LightKind, Occurrence, Placement, Point, Properties,
    Source, Sourced, VariantKind,
};
use crate::identity::{Label, Uuid};
use crate::length::Length;
use crate::room_edit::tests::built;
use crate::space::tests::{SPACE, STOREY};
use crate::variant_slot::SetVariantSlot;

const IN: i64 = 25_400_000;
const CAN: u8 = 150;
const STRIP: u8 = 151;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * IN)
}

fn user<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

/// A light of type `kind` at (`x`, 48) inches showing `kelvin`, `n` for its
/// label and id.
fn light(doc: &mut Document, n: u8, kind: u8, x: i64, kelvin: u32) -> Result<Uuid, String> {
    let id = uid(200 + n);
    let zero = || user(inches(0));
    doc.occurrences.insert(
        id,
        Occurrence {
            label: Label::try_from(format!("EQ-{n:03}")).map_err(|e| e.to_string())?,
            name: None,
            storey: STOREY,
            element_type: uid(kind),
            placement: Placement::CeilingMounted {
                x: user(inches(x)),
                y: user(inches(48)),
                rotation: Default::default(),
            },
            clearance: Clearance {
                front: zero(),
                back: zero(),
                left: zero(),
                right: zero(),
            },
            fixed: false,
            overlap_allowed: true,
            light: Some(Light {
                kind: LightKind::Spot,
                lumens: user(800),
                kelvin: user(kelvin),
                cone: None,
                ies: None,
            }),
            center: Point {
                x: inches(x),
                y: inches(48),
            },
        },
    );
    Ok(id)
}

/// The 120 x 96 in room with two cans (3000 K) and a strip in it, and a can
/// outside it.
fn setup() -> Result<(Document, [Uuid; 4]), String> {
    let (h, _, _) = built()?;
    let mut doc = h.document().clone();
    let a = light(&mut doc, 1, CAN, 40, 3000)?;
    let b = light(&mut doc, 2, CAN, 80, 3000)?;
    let strip = light(&mut doc, 3, STRIP, 60, 4000)?;
    let outside = light(&mut doc, 4, CAN, 300, 3000)?;
    Ok((doc, [a, b, strip, outside]))
}

fn options(kelvins: &[u32]) -> Vec<Uuid> {
    kelvins.iter().map(|k| color_temperature_id(*k)).collect()
}

fn set(slot: Option<Uuid>, owner: Uuid, offered: &[u32], selected: Option<u32>) -> Action {
    Action::SetVariantSlot(SetVariantSlot {
        slot,
        kind: VariantKind::ColorTemperature,
        face: None,
        owner,
        options: options(offered),
        selected: selected.map(color_temperature_id),
    })
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
    apply(doc, &cmd(n, action))
}

fn made(doc: &Document, n: u8, action: Action) -> Result<Document, String> {
    run(doc, n, action).map_err(|e| format!("{e:?}"))
}

fn new_id(n: u8) -> Uuid {
    Uuid::derive(
        cmd(n, set(None, uid(1), &[], None)).idempotency_key,
        "command",
        "0",
    )
}

#[test]
fn the_option_ids_are_fixed() {
    assert_eq!(COLOR_TEMPERATURES, [2700, 3000, 3500, 4000, 5000]);
    let ids: Vec<String> = COLOR_TEMPERATURES
        .iter()
        .map(|k| color_temperature_id(*k).to_string())
        .collect();
    assert_eq!(
        ids,
        [
            "e4deb700-fca1-54ec-9b3c-bd3081e4ad58",
            "60fa002e-0a50-5ea7-9c2e-64599a7977df",
            "bd3f636c-4f31-5760-a368-38c40738cc83",
            "df7bb8c1-d95e-5270-92f4-f983b06c9ca3",
            "d94a31e0-d247-5cee-979d-c92912177d17",
        ]
    );
    for k in COLOR_TEMPERATURES {
        assert_eq!(color_temperature_kelvin(color_temperature_id(k)), Some(k));
    }
    assert_eq!(color_temperature_kelvin(color_temperature_id(2800)), None);
    assert_eq!(color_temperature_kelvin(uid(1)), None);
}

#[test]
fn a_slot_is_created_replaced_selected_and_removed() -> Result<(), String> {
    let (doc, [a, ..]) = setup()?;
    // The options are kept in ascending order, whatever the order sent.
    let with = made(&doc, 1, set(None, a, &[4000, 2700, 3000], Some(3000)))?;
    let id = new_id(1);
    let slot = with.variant_slots.get(&id).ok_or("no slot")?;
    assert_eq!(
        (slot.owner, slot.kind, slot.selected),
        (a, VariantKind::ColorTemperature, color_temperature_id(3000))
    );
    assert_eq!(slot.options, options(&[2700, 3000, 4000]));
    let replaced = made(&with, 2, set(Some(id), a, &[3500, 5000], Some(5000)))?;
    assert_eq!(replaced.variant_slots.len(), 1);
    assert_eq!(replaced.variant_slots[&id].options, options(&[3500, 5000]));
    let picked = made(
        &with,
        3,
        Action::SetVariantSelection(SetVariantSelection {
            slot: id,
            selected: color_temperature_id(4000),
        }),
    )?;
    assert_eq!(
        picked.variant_slots[&id].selected,
        color_temperature_id(4000)
    );
    // The light's own value is not rewritten.
    assert_eq!(picked.occurrences[&a].light, doc.occurrences[&a].light);
    let removed = made(&with, 4, set(Some(id), a, &[], None))?;
    assert_eq!(removed.variant_slots, doc.variant_slots);
    Ok(())
}

#[test]
fn what_the_command_refuses() -> Result<(), String> {
    let (mut doc, [a, b, ..]) = setup()?;
    let invalid = |doc: &Document, action: Action| {
        let got = run(doc, 2, action.clone());
        assert!(
            matches!(got, Err(CommandError::InvalidArguments(_))),
            "{action:?}: {got:?}"
        );
    };
    invalid(&doc, set(None, a, &[3000], Some(3000)));
    invalid(&doc, set(None, a, &[3000, 3000], Some(3000)));
    invalid(&doc, set(None, a, &[3000, 2800], Some(3000)));
    invalid(&doc, set(None, a, &[3000, 4000], Some(2700)));
    invalid(&doc, set(None, a, &[3000, 4000], None));
    invalid(&doc, set(None, a, &[], None));
    invalid(&doc, set(None, SPACE, &[3000, 4000], Some(3000)));
    assert_eq!(
        run(&doc, 2, set(None, uid(99), &[3000, 4000], Some(3000))).err(),
        Some(CommandError::UnknownEntity(uid(99)))
    );
    if let Some(o) = doc.occurrences.get_mut(&b) {
        o.light = None;
    }
    invalid(&doc, set(None, b, &[3000, 4000], Some(3000)));
    let with = made(&doc, 1, set(None, a, &[3000, 4000], Some(3000)))?;
    let id = new_id(1);
    // One per fixture, and a slot keeps its owner and kind.
    invalid(&with, set(None, a, &[3000, 4000], Some(3000)));
    if let Some(o) = doc.occurrences.get(&a) {
        let mut two = with.clone();
        two.occurrences.insert(b, o.clone());
        invalid(&two, set(Some(id), b, &[3000, 4000], Some(3000)));
    }
    let mut as_material = set(Some(id), a, &[], None);
    if let Action::SetVariantSlot(s) = &mut as_material {
        s.kind = VariantKind::Material;
    }
    invalid(&with, as_material);
    Ok(())
}

#[test]
fn deleting_the_fixture_takes_its_slot() -> Result<(), String> {
    let (doc, [a, ..]) = setup()?;
    let with = made(&doc, 1, set(None, a, &[3000, 4000], Some(3000)))?;
    let entities = EntitySet::new([a]).ok_or("no entity")?;
    let gone = made(&with, 2, Action::DeleteEntity(DeleteEntity { entities }))?;
    assert!(gone.variant_slots.is_empty());
    Ok(())
}

#[test]
fn a_group_is_the_same_type_in_the_room() -> Result<(), String> {
    let (mut doc, [a, b, strip, outside]) = setup()?;
    assert_eq!(color_temperature_group(&doc, a), vec![a, b]);
    assert_eq!(color_temperature_group(&doc, b), vec![a, b]);
    assert_eq!(color_temperature_group(&doc, strip), vec![strip]);
    // In no room: alone, though another can of its type stands there.
    let other = light(&mut doc, 5, CAN, 340, 3000)?;
    assert_eq!(color_temperature_group(&doc, outside), vec![outside]);
    assert_eq!(color_temperature_group(&doc, other), vec![other]);
    if let Some(o) = doc.occurrences.get_mut(&b) {
        o.light = None;
    }
    assert_eq!(color_temperature_group(&doc, a), vec![a]);
    assert_eq!(color_temperature_group(&doc, b), Vec::<Uuid>::new());
    assert_eq!(color_temperature_group(&doc, uid(99)), Vec::<Uuid>::new());
    Ok(())
}

#[test]
fn a_group_is_the_same_ceiling_grid_before_the_room() -> Result<(), String> {
    let (mut doc, [a, b, strip, outside]) = setup()?;
    doc.features.insert(
        uid(160),
        Feature {
            operator: "ceiling_light_grid".into(),
            version: 1,
            parameters: Properties::new(),
            targets: vec![SPACE],
            children: vec![a, strip, outside],
            proposed: Vec::new(),
        },
    );
    // The grid's lights, whatever their type and wherever they stand.
    assert_eq!(color_temperature_group(&doc, a), vec![a, strip, outside]);
    // A light outside every grid keeps the room rule, grid lights included.
    assert_eq!(color_temperature_group(&doc, b), vec![a, b]);
    Ok(())
}

proptest! {
    /// Whatever is sent: a fixture has at most one color temperature slot,
    /// which shows one of its two or more catalog values.
    #[test]
    fn a_slot_always_holds_a_catalog_value(
        steps in prop::collection::vec(
            (
                0usize..4,
                any::<bool>(),
                prop::collection::vec(0usize..6, 0..4),
                prop::option::of(0usize..6),
            ),
            1..8,
        )
    ) {
        let (mut doc, fixtures) = setup().map_err(TestCaseError::fail)?;
        let kelvin = |i: usize| [2700, 3000, 3500, 4000, 5000, 6500][i];
        for (n, (owner, existing, offered, selected)) in (100u8..).zip(steps) {
            let slot = existing.then(|| doc.variant_slots.keys().next().copied()).flatten();
            let offered: Vec<u32> = offered.into_iter().map(kelvin).collect();
            let action = set(slot, fixtures[owner], &offered, selected.map(kelvin));
            if let Ok(next) = run(&doc, n, action) {
                doc = next;
            }
            let mut seen = BTreeSet::new();
            for s in doc.variant_slots.values() {
                prop_assert!(seen.insert(s.owner));
                prop_assert!(s.options.len() >= 2 && s.options.contains(&s.selected));
                let k: Vec<u32> = s.options.iter().filter_map(|o| color_temperature_kelvin(*o)).collect();
                prop_assert_eq!(k.len(), s.options.len());
                prop_assert!(k.windows(2).all(|w| w[0] < w[1]));
            }
        }
    }
}
