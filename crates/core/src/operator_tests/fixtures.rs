//! Light fixtures through the commands (T-560): the cone angle, the plan
//! rotation of a ceiling item, and what the light grid places.

use super::*;
use crate::create::{CreateElementType, PlaceOccurrence};
use crate::document::{Authority, Light, LightKind, QuarterTurns};
use crate::fixture_model::Fixture;
use crate::items::footprint;
use crate::params::{Unit, proposed_items};

fn fixture_type(n: u8, fixture: &Fixture) -> Result<(Command, Uuid), Box<dyn Error>> {
    let t = fixture.element_type("Fixture", Authority::ProposedDefault)?;
    let c = cmd(
        n,
        Action::CreateElementType(CreateElementType {
            name: t.name,
            declared_dimensions: t.declared_dimensions,
            fidelity: Some(t.fidelity),
            properties: t.properties,
            source: t.source,
            license: t.license,
        }),
    );
    let id = feature_id(&c);
    Ok((c, id))
}

fn can() -> Result<Fixture, Box<dyn Error>> {
    Ok(Fixture::can_light(l(6 * IN))?)
}

fn strip() -> Result<Fixture, Box<dyn Error>> {
    Ok(Fixture::fluorescent(2, l(48 * IN), l(0))?)
}

fn user<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn place(
    doc: &Document,
    element_type: Uuid,
    rotation: u8,
    light: Option<Light>,
) -> Result<Action, Box<dyn Error>> {
    Ok(Action::PlaceOccurrence(PlaceOccurrence {
        storey: *doc.storeys.keys().next().ok_or("no storey")?,
        element_type,
        placement: Placement::CeilingMounted {
            x: user(l(60 * IN)),
            y: user(l(48 * IN)),
            rotation: QuarterTurns::new(rotation).ok_or("turns")?,
        },
        clearance: None,
        fixed: false,
        overlap_allowed: true,
        light,
    }))
}

fn light(kind: LightKind, cone: Option<u32>) -> Light {
    Light {
        kind,
        lumens: user(800),
        kelvin: user(3000),
        cone: cone.map(user),
        ies: None,
    }
}

/// The document after placing `light` on a can, through propose and commit,
/// which fill the catalog defaults.
fn placed(light: Light) -> Result<(Document, Uuid), Box<dyn Error>> {
    let (mut doc, _, _, _, _) = room_doc()?;
    doc.spaces.clear();
    let (make, kind) = fixture_type(1, &can()?)?;
    let doc = apply(&doc, &make)?;
    let c = cmd(2, place(&doc, kind, 0, Some(light))?);
    let id = feature_id(&c);
    let mut history = History::new(derive(doc)?.document);
    let p = propose(&history, &ProposedAction::Commands { commands: vec![c] })?;
    commit(&mut history, &p, 1, "test")?;
    Ok((history.document().clone(), id))
}

#[test]
fn a_cone_angle_outside_1_to_180_is_refused() -> Res {
    for cone in [1, 90, 180] {
        let (doc, id) = placed(light(LightKind::Spot, Some(cone)))?;
        let l = doc.occurrences.get(&id).and_then(|o| o.light.clone());
        assert_eq!(l.and_then(|l| l.cone), Some(user(cone)));
    }
    for bad in [
        light(LightKind::Spot, Some(0)),
        light(LightKind::Spot, Some(181)),
        light(LightKind::Spot, Some(u32::MAX)),
        light(LightKind::Rect, Some(90)),
        light(LightKind::Point, Some(90)),
    ] {
        assert!(placed(bad.clone()).is_err(), "{bad:?}");
    }
    Ok(())
}

#[test]
fn a_spot_without_a_cone_takes_the_catalog_one() -> Res {
    let (doc, id) = placed(light(LightKind::Spot, None))?;
    let cone = doc
        .occurrences
        .get(&id)
        .and_then(|o| o.light.clone())
        .and_then(|l| l.cone);
    assert_eq!(
        cone,
        Some(Sourced {
            value: 90,
            source: Source::Proposed
        })
    );
    let items = proposed_items(&doc)?;
    let item = items
        .iter()
        .find(|p| p.entity == id && p.field == "/light/cone")
        .ok_or("the cone is not listed")?;
    assert_eq!(item.unit, Unit::Degrees);
    // A rect light has no cone.
    let (doc, id) = placed(light(LightKind::Rect, None))?;
    let light = doc.occurrences.get(&id).and_then(|o| o.light.clone());
    assert_eq!(light.and_then(|l| l.cone), None);
    assert!(!to_canonical_json(&doc)?.contains("\"cone\""));
    Ok(())
}

#[test]
fn a_ceiling_fixture_turns_in_plan() -> Res {
    let (mut doc, _, _, _, _) = room_doc()?;
    doc.spaces.clear();
    let (make, kind) = fixture_type(1, &strip()?)?;
    let doc = apply(&doc, &make)?;
    let size = |turns: u8| -> Result<[i64; 2], Box<dyn Error>> {
        let c = cmd(2, place(&doc, kind, turns, None)?);
        let after = apply(&doc, &c)?;
        let f = footprint(&after, feature_id(&c))?;
        // An unturned fixture is stored as before ceiling items could turn.
        let o = after.occurrences.get(&feature_id(&c)).ok_or("not placed")?;
        let text = to_canonical_json(&o.placement)?;
        assert_eq!(text.contains("\"rotation\""), turns != 0, "{text}");
        Ok([
            f.max.x.nanometers() - f.min.x.nanometers(),
            f.max.y.nanometers() - f.min.y.nanometers(),
        ])
    };
    assert_eq!(size(0)?, [48 * IN, 5 * IN]);
    assert_eq!(size(1)?, [5 * IN, 48 * IN]);
    Ok(())
}

fn grid(fixture: &Fixture, extra: &[(&str, PropertyValue)]) -> Result<Vec<Light>, Box<dyn Error>> {
    let (doc, _, space, _, _) = room_doc()?;
    let (make, kind) = fixture_type(1, fixture)?;
    let doc = apply(&doc, &make)?;
    let mut items = vec![("fixture", text(&kind.to_string()))];
    items.extend_from_slice(extra);
    let c = cmd(2, apply_op("ceiling_light_grid", params(&items), &[space]));
    let after = apply(&doc, &c)?;
    let f = after.features.get(&feature_id(&c)).ok_or("no feature")?;
    f.children
        .iter()
        .map(|id| {
            after
                .occurrences
                .get(id)
                .and_then(|o| o.light.clone())
                .ok_or_else(|| "no light".into())
        })
        .collect()
}

#[test]
fn a_grid_of_cans_places_spots_with_the_catalog_values() -> Res {
    let lights = grid(&can()?, &[])?;
    assert_eq!(lights.len(), 6);
    for l in lights {
        assert_eq!(l, can()?.default_light());
    }
    // What the command states wins.
    for l in grid(&can()?, &[("lumens", PropertyValue::Integer(1200))])? {
        assert_eq!(
            (l.lumens.value, l.lumens.source),
            (1200, Source::UserStated)
        );
        assert_eq!(l.kelvin.value, 3000);
    }
    Ok(())
}

#[test]
fn a_grid_of_strips_places_rects_with_the_catalog_values() -> Res {
    for l in grid(&strip()?, &[])? {
        assert_eq!(l, strip()?.default_light());
    }
    Ok(())
}

/// Any other element type keeps what the grid placed before T-560.
#[test]
fn a_grid_of_another_type_is_unchanged() -> Res {
    let (doc, _, space, _, kind) = room_doc()?;
    let c = cmd(
        1,
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&kind.to_string()))]),
            &[space],
        ),
    );
    let after = apply(&doc, &c)?;
    let f = after.features.get(&feature_id(&c)).ok_or("no feature")?;
    for id in &f.children {
        let l = after
            .occurrences
            .get(id)
            .and_then(|o| o.light.clone())
            .ok_or("no light")?;
        assert_eq!(
            (l.kind, l.lumens.value, l.kelvin.value, l.cone),
            (LightKind::Rect, 3000, 3500, None)
        );
    }
    Ok(())
}
