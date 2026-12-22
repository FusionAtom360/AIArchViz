//! A barn door's leaf thickness (T-579, DEC-81).

use super::*;
use crate::defaults::BARN_LEAF_THICKNESS;
use crate::params::required_parameters;

fn with_thickness(leaf_thickness: Option<Length>, overlap: Option<Length>) -> Option<StyleRequest> {
    Some(StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap,
        standoff: None,
        rail_height: None,
        leaf_thickness,
    })
}

fn stored_thickness(doc: &Document, id: Uuid) -> Result<Option<Sourced<Length>>, String> {
    match style_of(doc, id)? {
        Some(OpeningStyle::Barn { leaf_thickness, .. }) => Ok(leaf_thickness),
        other => Err(format!("{other:?}")),
    }
}

fn run(doc: &Document, style: Option<StyleRequest>) -> Result<Document, String> {
    let (id, _) = doc.openings.iter().next().ok_or("no opening")?;
    apply(doc, &style_command(*id, style)).map_err(|e| format!("{e:?}"))
}

/// A barn door as a document saved before the field holds it.
fn old_barn_door() -> Result<(Document, Uuid), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let mut doc = run(&door, Some(barn()))?;
    if let Some(OpeningStyle::Barn { leaf_thickness, .. }) =
        doc.openings.get_mut(&d).and_then(|o| o.style.as_mut())
    {
        *leaf_thickness = None;
    }
    Ok((doc, d))
}

#[test]
fn a_document_without_the_field_round_trips_to_the_same_bytes() -> Result<(), String> {
    let (doc, d) = old_barn_door()?;
    let text = bytes(&doc);
    assert!(!text.contains("leaf_thickness"), "{text}");
    let loaded = from_canonical_json(&text).map_err(|e| e.to_string())?;
    assert_eq!(stored_thickness(&loaded, d)?, None);
    assert_eq!(bytes(&loaded), text);
    // It is the catalog value, still to be confirmed.
    let listed = required_parameters(&loaded).map_err(|e| e.to_string())?;
    let item = listed
        .iter()
        .find(|p| p.entity == d && p.field == "/style/leaf_thickness")
        .ok_or("not listed")?;
    assert_eq!(item.proposed_display.as_deref(), Some("0'-1 3/4\""));
    Ok(())
}

#[test]
fn a_new_barn_door_stores_the_catalog_thickness_as_proposed() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let doc = run(&door, Some(barn()))?;
    assert_eq!(
        stored_thickness(&doc, d)?,
        Some(proposed(BARN_LEAF_THICKNESS))
    );
    let listed = required_parameters(&doc).map_err(|e| e.to_string())?;
    let count = listed
        .iter()
        .filter(|p| p.entity == d && p.field == "/style/leaf_thickness")
        .count();
    assert_eq!(count, 1);
    // Stated, then kept while another field changes.
    let doc = run(&doc, with_thickness(Some(inches(2)), None))?;
    assert_eq!(stored_thickness(&doc, d)?, Some(stated(inches(2))));
    let doc = run(&doc, with_thickness(None, Some(inches(3))))?;
    assert_eq!(stored_thickness(&doc, d)?, Some(stated(inches(2))));
    Ok(())
}

#[test]
fn editing_another_field_of_an_old_door_leaves_the_thickness_absent() -> Result<(), String> {
    let (doc, d) = old_barn_door()?;
    let doc = run(&doc, with_thickness(None, Some(inches(3))))?;
    assert_eq!(stored_thickness(&doc, d)?, None);
    Ok(())
}

#[test]
fn a_leaf_under_half_an_inch_is_refused() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let half = Length::from_nanometers(IN / 2);
    for bad in [
        inches(-1),
        inches(0),
        Length::from_nanometers(IN / 2 - 1),
        Length::from_nanometers(i64::MAX),
    ] {
        let c = style_command(d, with_thickness(Some(bad), None));
        assert!(invalid(apply(&door, &c)), "{bad:?}");
    }
    let doc = run(&door, with_thickness(Some(half), None))?;
    assert_eq!(stored_thickness(&doc, d)?, Some(stated(half)));
    Ok(())
}

#[test]
fn the_echo_says_the_thickness_and_an_off_grid_one_is_refused() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let c = style_command(d, with_thickness(Some(inches(2)), None));
    let after = apply(&door, &c).map_err(|e| format!("{e:?}"))?;
    let text = crate::echo::render(&door, &after, &c);
    assert!(text.contains(", leaf 0'-2\" thick"), "{text}");
    let c = style_command(d, Some(barn()));
    let after = apply(&door, &c).map_err(|e| format!("{e:?}"))?;
    let text = crate::echo::render(&door, &after, &c);
    assert!(
        text.contains(", leaf 0'-1 3/4\" thick (Proposed)"),
        "{text}"
    );
    let off = Length::from_nanometers(2 * IN + 1);
    let bad = ProposedAction::Commands {
        commands: vec![style_command(d, with_thickness(Some(off), None))],
    };
    assert!(matches!(
        propose(&History::new(door), &bad),
        Err(ProposeError::Command {
            error: CommandError::OffGrid { .. },
            ..
        })
    ));
    Ok(())
}

/// Done when: the slid zone follows the thickness exactly.
#[test]
fn the_zone_reaches_standoff_plus_thickness_from_the_face() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    for nm in [IN / 2, IN, 7 * IN / 4, 4 * IN] {
        let t = Length::from_nanometers(nm);
        let doc = run(&door, with_thickness(Some(t), None))?;
        let zone = crate::door_zone::door_zone(&doc, d)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("no zone")?;
        let crate::door_zone::ZoneShape::Barn(zone) = zone.shape else {
            return Err("not a barn zone".into());
        };
        for r in [zone.closed_leaf, zone.slid_leaf, zone.track] {
            // The wall runs along X, so the depth is along Y.
            let depth = r.max.y.nanometers() - r.min.y.nanometers();
            assert_eq!(depth, 2 * IN + nm);
        }
    }
    Ok(())
}
