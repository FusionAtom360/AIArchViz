use super::*;
use std::collections::BTreeSet;

use crate::canonical::{from_canonical_json, to_canonical_json};
use crate::command::tests::{cmd, uid};
use crate::command::{Action, apply};
use crate::delete::{DeleteEntity, EntitySet};
use crate::document::{
    Clearance, Light, LightKind, Occurrence, Placement, Point, Source, Sourced, VariantKind,
};
use crate::identity::Label;
use crate::length::Length;
use crate::room_edit::tests::built;
use crate::space::tests::{SPACE, STOREY};
use crate::variant_slot::SetVariantSlot;
use proptest::prelude::*;

const IN: i64 = 25_400_000;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * IN)
}

fn user<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn entry(fixture: Uuid, lumens: u32, kelvin: u32, on: bool) -> LightingEntry {
    LightingEntry {
        fixture,
        lumens: user(lumens),
        kelvin: user(kelvin),
        on,
    }
}

/// A can light at (`x`, `y`) inches, `n` for its label and id.
fn light_at(doc: &mut Document, n: u8, x: i64, y: i64) -> Result<Uuid, String> {
    let id = uid(200 + n);
    doc.occurrences.insert(
        id,
        Occurrence {
            label: Label::try_from(format!("EQ-{n:03}")).map_err(|e| e.to_string())?,
            name: None,
            storey: STOREY,
            element_type: uid(150),
            placement: Placement::CeilingMounted {
                x: user(inches(x)),
                y: user(inches(y)),
                rotation: Default::default(),
            },
            clearance: Clearance {
                front: user(inches(0)),
                back: user(inches(0)),
                left: user(inches(0)),
                right: user(inches(0)),
            },
            fixed: false,
            overlap_allowed: true,
            light: Some(Light {
                kind: LightKind::Spot,
                lumens: user(800),
                kelvin: user(2700),
                cone: None,
                ies: None,
            }),
            center: Point {
                x: inches(x),
                y: inches(y),
            },
        },
    );
    Ok(id)
}

/// The 120 x 96 in room with two can lights in it and one outside it; its
/// wall, and the three fixtures.
fn setup() -> Result<(Document, Uuid, [Uuid; 3]), String> {
    let (h, _, _) = built()?;
    let mut doc = h.document().clone();
    let wall = *doc.walls.keys().next().ok_or("no wall")?;
    let a = light_at(&mut doc, 1, 40, 48)?;
    let b = light_at(&mut doc, 2, 80, 48)?;
    let outside = light_at(&mut doc, 3, 300, 48)?;
    Ok((doc, wall, [a, b, outside]))
}

fn id_of(n: u8) -> Uuid {
    Uuid::derive(
        cmd(n, Action::CreateLightingPreset(blank())).idempotency_key,
        "command",
        "0",
    )
}

fn blank() -> CreateLightingPreset {
    CreateLightingPreset {
        name: String::new(),
        entries: Vec::new(),
    }
}

fn create(name: &str, entries: Vec<LightingEntry>) -> Action {
    Action::CreateLightingPreset(CreateLightingPreset {
        name: name.to_string(),
        entries,
    })
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
    apply(doc, &cmd(n, action))
}

/// Two presets on the first two fixtures: `id_of(1)` and `id_of(2)`.
fn with_presets(doc: &Document, [a, b, _]: [Uuid; 3]) -> Result<Document, String> {
    let doc = run(
        doc,
        1,
        create(
            "Evening",
            vec![entry(b, 300, 2200, true), entry(a, 150, 2200, true)],
        ),
    )
    .map_err(|e| format!("{e:?}"))?;
    run(
        &doc,
        2,
        create(
            "Bright",
            vec![entry(a, 900, 4000, true), entry(b, 0, 4000, false)],
        ),
    )
    .map_err(|e| format!("{e:?}"))
}

fn slot(slot: Option<Uuid>, owner: Uuid, options: &[Uuid], selected: Option<Uuid>) -> Action {
    Action::SetVariantSlot(SetVariantSlot {
        slot,
        kind: VariantKind::Lighting,
        face: None,
        owner,
        options: options.to_vec(),
        selected,
    })
}

fn invalid(doc: &Document, n: u8, action: Action) {
    let got = run(doc, n, action.clone());
    assert!(
        matches!(got, Err(CommandError::InvalidArguments(_))),
        "{action:?}: {got:?}"
    );
}

#[test]
fn a_preset_is_stored_with_its_entries_sorted_by_fixture() -> Result<(), String> {
    let (doc, _, fixtures @ [a, b, _]) = setup()?;
    let made = with_presets(&doc, fixtures)?;
    let preset = made.lighting_presets.get(&id_of(1)).ok_or("no preset")?;
    assert_eq!(preset.name, "Evening");
    assert_eq!(
        preset.entries,
        vec![entry(a, 150, 2200, true), entry(b, 300, 2200, true)]
    );
    assert_eq!(made.lighting_presets.len(), 2);
    assert!(made.lighting_presets[&id_of(2)].entries[1].lumens.value == 0);
    Ok(())
}

#[test]
fn a_name_is_trimmed() -> Result<(), String> {
    let (doc, _, [a, ..]) = setup()?;
    let made = run(&doc, 1, create("  Dim  ", vec![entry(a, 10, 2700, true)]))
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(made.lighting_presets[&id_of(1)].name, "Dim");
    Ok(())
}

#[test]
fn what_a_preset_refuses() -> Result<(), String> {
    let (doc, wall, [a, b, _]) = setup()?;
    invalid(&doc, 1, create("", vec![entry(a, 1, 2700, true)]));
    invalid(&doc, 1, create("   ", vec![entry(a, 1, 2700, true)]));
    invalid(&doc, 1, create("Empty", vec![]));
    invalid(
        &doc,
        1,
        create(
            "Twice",
            vec![entry(a, 1, 2700, true), entry(a, 2, 2700, false)],
        ),
    );
    // A kelvin of zero is not a color temperature.
    invalid(&doc, 1, create("Black", vec![entry(a, 1, 0, true)]));
    // The wall is not a fixture, and a fixture without a light is not one.
    invalid(&doc, 1, create("Wall", vec![entry(wall, 1, 2700, true)]));
    assert_eq!(
        run(
            &doc,
            1,
            create("Ghost", vec![entry(uid(99), 1, 2700, true)])
        )
        .err(),
        Some(CommandError::UnknownEntity(uid(99)))
    );
    let mut unlit = doc.clone();
    if let Some(o) = unlit.occurrences.get_mut(&b) {
        o.light = None;
    }
    invalid(&unlit, 1, create("Unlit", vec![entry(b, 1, 2700, true)]));
    Ok(())
}

#[test]
fn a_lighting_slot_is_created_replaced_and_removed_on_a_space() -> Result<(), String> {
    let (doc, _, fixtures) = setup()?;
    let doc = with_presets(&doc, fixtures)?;
    let (p1, p2) = (id_of(1), id_of(2));
    let made =
        run(&doc, 3, slot(None, SPACE, &[p1, p2], Some(p2))).map_err(|e| format!("{e:?}"))?;
    let id = id_of(3);
    let s = made.variant_slots.get(&id).ok_or("no slot")?;
    assert_eq!(
        (s.owner, s.kind, s.selected),
        (SPACE, VariantKind::Lighting, p2)
    );
    assert_eq!(s.options, vec![p1, p2]);
    let replaced =
        run(&made, 4, slot(Some(id), SPACE, &[p2, p1], Some(p1))).map_err(|e| format!("{e:?}"))?;
    assert_eq!(replaced.variant_slots[&id].options, vec![p2, p1]);
    let removed = run(&made, 5, slot(Some(id), SPACE, &[], None)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        to_canonical_json(&removed).map_err(|e| e.to_string())?,
        to_canonical_json(&doc).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[test]
fn what_a_lighting_slot_refuses() -> Result<(), String> {
    let (doc, wall, fixtures @ [a, _, outside]) = setup()?;
    let doc = with_presets(&doc, fixtures)?;
    let (p1, p2) = (id_of(1), id_of(2));
    invalid(&doc, 3, slot(None, SPACE, &[p1], Some(p1)));
    invalid(&doc, 3, slot(None, SPACE, &[p1, p1], Some(p1)));
    invalid(&doc, 3, slot(None, SPACE, &[p1, p2], None));
    invalid(&doc, 3, slot(None, SPACE, &[p1, p2], Some(uid(98))));
    invalid(&doc, 3, slot(None, SPACE, &[], None));
    // The owner is a space, not a wall or a fixture.
    invalid(&doc, 3, slot(None, wall, &[p1, p2], Some(p1)));
    invalid(&doc, 3, slot(None, a, &[p1, p2], Some(p1)));
    assert_eq!(
        run(&doc, 3, slot(None, uid(99), &[p1, p2], Some(p1))).err(),
        Some(CommandError::UnknownEntity(uid(99)))
    );
    // An option is a preset, not a material or a fixture.
    invalid(&doc, 3, slot(None, SPACE, &[p1, a], Some(p1)));
    assert_eq!(
        run(&doc, 3, slot(None, SPACE, &[p1, uid(97)], Some(p1))).err(),
        Some(CommandError::UnknownEntity(uid(97)))
    );
    // A preset that sets a light outside the space does not belong to it.
    let far = run(&doc, 3, create("Far", vec![entry(outside, 1, 2700, true)]))
        .map_err(|e| format!("{e:?}"))?;
    invalid(&far, 4, slot(None, SPACE, &[p1, id_of(3)], Some(p1)));
    // The model kind is not a command of this kind.
    let mut model = slot(None, SPACE, &[p1, p2], Some(p1));
    if let Action::SetVariantSlot(a) = &mut model {
        a.kind = VariantKind::Model;
    }
    invalid(&doc, 3, model);
    // One lighting slot per space, and a slot keeps its owner and its kind.
    let made =
        run(&doc, 3, slot(None, SPACE, &[p1, p2], Some(p1))).map_err(|e| format!("{e:?}"))?;
    invalid(&made, 4, slot(None, SPACE, &[p1, p2], Some(p1)));
    invalid(&made, 4, slot(Some(id_of(3)), wall, &[p1, p2], Some(p1)));
    let mut as_material = slot(Some(id_of(3)), SPACE, &[p1, p2], Some(p1));
    if let Action::SetVariantSlot(a) = &mut as_material {
        a.kind = VariantKind::Material;
    }
    invalid(&made, 4, as_material);
    Ok(())
}

#[test]
fn the_selection_of_a_lighting_slot_is_a_preset_of_it() -> Result<(), String> {
    let (doc, _, fixtures) = setup()?;
    let doc = with_presets(&doc, fixtures)?;
    let (p1, p2) = (id_of(1), id_of(2));
    let made =
        run(&doc, 3, slot(None, SPACE, &[p1, p2], Some(p1))).map_err(|e| format!("{e:?}"))?;
    let select = |n: u8, option: Uuid| {
        run(
            &made,
            n,
            Action::SetVariantSelection(crate::command::SetVariantSelection {
                slot: id_of(3),
                selected: option,
            }),
        )
    };
    let picked = select(4, p2).map_err(|e| format!("{e:?}"))?;
    assert_eq!(picked.variant_slots[&id_of(3)].selected, p2);
    assert!(select(5, uid(96)).is_err());
    Ok(())
}

#[test]
fn a_preset_in_a_slot_or_a_fixture_in_a_preset_cannot_be_deleted() -> Result<(), String> {
    let (doc, _, fixtures @ [a, ..]) = setup()?;
    let doc = with_presets(&doc, fixtures)?;
    let (p1, p2) = (id_of(1), id_of(2));
    let delete = |id| {
        EntitySet::new([id])
            .map(|entities| Action::DeleteEntity(DeleteEntity { entities }))
            .ok_or("no entity")
    };
    // A fixture some preset sets.
    assert!(matches!(
        run(&doc, 3, delete(a)?),
        Err(CommandError::InUse { .. })
    ));
    // A preset no slot offers goes; one a slot offers does not.
    let made =
        run(&doc, 3, slot(None, SPACE, &[p1, p2], Some(p1))).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        run(&made, 4, delete(p1)?),
        Err(CommandError::InUse { .. })
    ));
    let alone = run(&doc, 4, delete(p1)?).map_err(|e| format!("{e:?}"))?;
    assert!(!alone.lighting_presets.contains_key(&p1));
    // The space takes its slot and keeps the presets.
    let gone = run(&made, 5, delete(SPACE)?).map_err(|e| format!("{e:?}"))?;
    assert!(gone.variant_slots.is_empty());
    assert_eq!(gone.lighting_presets.len(), 2);
    Ok(())
}

#[test]
fn a_material_command_without_a_kind_still_means_material() -> Result<(), String> {
    let text = format!(
        r#"{{"slot":null,"owner":"{}","options":[],"selected":null}}"#,
        uid(1)
    );
    let parsed: SetVariantSlot = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(parsed.kind, VariantKind::Material);
    Ok(())
}

#[test]
fn a_document_without_presets_is_written_as_before() -> Result<(), String> {
    let (doc, _, fixtures) = setup()?;
    let text = to_canonical_json(&doc).map_err(|e| e.to_string())?;
    assert!(!text.contains("lighting_presets"));
    let with = with_presets(&doc, fixtures)?;
    let text = to_canonical_json(&with).map_err(|e| e.to_string())?;
    assert!(text.contains("lighting_presets"));
    assert_eq!(from_canonical_json(&text).map_err(|e| e.to_string())?, with);
    Ok(())
}

proptest! {
    /// Whatever is sent, accepted or refused: every preset names fixtures
    /// with lights, each once and in order, and every lighting slot is on a
    /// space and offers two or more different presets, one selected, that
    /// set lights in that space only.
    #[test]
    fn presets_and_lighting_slots_stay_valid(
        steps in prop::collection::vec(
            (
                any::<bool>(),
                prop::collection::vec((0usize..4, 0u32..1000, 1000u32..6000, any::<bool>()), 0..4),
                prop::collection::vec(0usize..3, 0..4),
                prop::option::of(0usize..3),
            ),
            1..10,
        )
    ) {
        let (mut doc, wall, fixtures) = setup().map_err(TestCaseError::fail)?;
        let ids = [fixtures[0], fixtures[1], fixtures[2], wall];
        for (n, (make_slot, entries, options, selected)) in (100u8..).zip(steps) {
            let action = if make_slot {
                let presets: Vec<Uuid> = doc.lighting_presets.keys().copied().collect();
                let pick = |i: &usize| presets.get(*i).copied().unwrap_or_else(|| uid(77));
                let options: Vec<Uuid> = options.iter().map(pick).collect();
                let selected = selected.map(|i| pick(&i));
                let existing = doc.variant_slots.keys().next().copied();
                slot(existing.filter(|_| n % 2 == 0), SPACE, &options, selected)
            } else {
                create(
                    "P",
                    entries
                        .iter()
                        .map(|(f, l, k, on)| entry(ids[*f], *l, *k, *on))
                        .collect(),
                )
            };
            if let Ok(next) = run(&doc, n, action) {
                doc = next;
            }
            for p in doc.lighting_presets.values() {
                prop_assert!(!p.entries.is_empty() && !p.name.is_empty());
                let fixtures: Vec<Uuid> = p.entries.iter().map(|e| e.fixture).collect();
                prop_assert!(fixtures.windows(2).all(|w| w[0] < w[1]));
                for f in &fixtures {
                    prop_assert!(doc.occurrences.get(f).is_some_and(|o| o.light.is_some()));
                }
            }
            let mut owners = BTreeSet::new();
            for s in doc.variant_slots.values() {
                prop_assert!(s.options.contains(&s.selected));
                let distinct: BTreeSet<&Uuid> = s.options.iter().collect();
                prop_assert!(distinct.len() == s.options.len() && distinct.len() >= 2);
                if s.kind == VariantKind::Lighting {
                    prop_assert!(owners.insert(s.owner));
                    prop_assert!(doc.spaces.contains_key(&s.owner));
                    for o in &s.options {
                        let p = doc.lighting_presets.get(o);
                        prop_assert!(p.is_some());
                    }
                }
            }
        }
    }
}
