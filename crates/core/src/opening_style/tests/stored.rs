//! Tests of the stored form, undo and echo of opening styles (DEC-61, T-550).

use super::*;

/// Done when: a document without styles loads and re-serializes to the same
/// bytes, and says nothing of a style.
#[test]
fn a_document_without_styles_round_trips_to_the_same_bytes() -> Result<(), String> {
    let (doc, _) = opening_doc(OpeningKind::Door)?;
    let text = bytes(&doc);
    assert!(!text.contains("style"), "a plain opening writes no style");
    let loaded = from_canonical_json(&text).map_err(|e| e.to_string())?;
    assert_eq!(bytes(&loaded), text);
    assert_eq!(loaded, doc);
    Ok(())
}

/// Done when: the same command twice gives identical bytes.
#[test]
fn the_same_command_twice_gives_identical_bytes() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let c = style_command(d, hinged(Some(HostEnd::NodeB), None, Some(100)));
    let once = apply(&door, &c).map_err(|e| format!("{e:?}"))?;
    let again = apply(&door, &c).map_err(|e| format!("{e:?}"))?;
    assert_eq!(bytes(&once), bytes(&again));
    // Applying it to its own result changes nothing either.
    let twice = apply(&once, &c).map_err(|e| format!("{e:?}"))?;
    assert_eq!(bytes(&twice), bytes(&once));
    let reloaded = from_canonical_json(&bytes(&once)).map_err(|e| e.to_string())?;
    assert_eq!(bytes(&reloaded), bytes(&once));
    Ok(())
}

/// Done when: adding a window style value later changes no existing golden.
/// Every style serializes as a tagged object of its own fields, so a new
/// variant adds a new `kind` and touches no other; the four forms are pinned.
#[test]
fn each_style_has_its_own_pinned_serialized_form() -> Result<(), String> {
    let styles = [
        OpeningStyle::Hinged {
            hinge: stated(HostEnd::NodeB),
            swing_to: proposed(WallSide::Right),
            swing_angle: proposed(90),
        },
        OpeningStyle::Garage {
            panel_count: proposed(4),
            open_to: proposed(WallSide::Left),
        },
        OpeningStyle::Barn {
            slide_toward: proposed(HostEnd::NodeB),
            mount_face: stated(WallSide::Left),
            overlap: proposed(inches(2)),
            standoff: proposed(inches(2)),
            rail_height: stated(inches(4)),
            leaf_thickness: None,
        },
        OpeningStyle::Slider2,
    ];
    let mut text = String::new();
    for style in &styles {
        let json = serde_json::to_string_pretty(style).map_err(|e| e.to_string())?;
        let back: OpeningStyle = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        assert_eq!(&back, style);
        text.push_str(&json);
        text.push('\n');
    }
    assert!(text.contains(r#""kind": "slider_2""#));
    insta::assert_snapshot!(text);
    // An unknown style is a load error with a message, never a panic.
    let unknown = serde_json::from_str::<OpeningStyle>(r#"{"kind":"casement"}"#);
    assert!(unknown.is_err());
    Ok(())
}

/// Done when: moving or resizing a wall keeps the style, and `hinge` stays
/// the same edge.
#[test]
fn moving_or_resizing_a_wall_keeps_the_style_and_the_hinge_edge() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let door = apply(
        &door,
        &style_command(
            d,
            hinged(Some(HostEnd::NodeB), Some(WallSide::Right), Some(100)),
        ),
    )
    .map_err(|e| format!("{e:?}"))?;
    let mut h = History::new(door);
    let style = style_of(h.document(), d)?;
    let (_, wall, a) = with_wall();
    let node_b = h
        .document()
        .walls
        .get(&wall)
        .map(|w| w.node_b)
        .ok_or("no wall")?;
    for (i, (node, axis, nm)) in [(node_b, Axis::X, 25), (a, Axis::X, 2), (node_b, Axis::Y, 3)]
        .into_iter()
        .enumerate()
    {
        let c = cmd(
            10 + u8::try_from(i).map_err(|e| e.to_string())?,
            Action::SetConstraintValue(crate::command::SetConstraintValue {
                target: DimensionTarget::NodeCoordinate { node, axis },
                value: Length::from_nanometers(nm * 304_800_000),
                status: None,
                source: None,
            }),
        );
        let p = propose(&h, &ProposedAction::Commands { commands: vec![c] })
            .map_err(|e| e.to_string())?;
        commit(
            &mut h,
            &p,
            i64::try_from(i).map_err(|e| e.to_string())?,
            "user",
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(style_of(h.document(), d)?, style, "step {i}");
    }
    Ok(())
}

/// Done when: through propose, the same command is checked on the grid and
/// undo restores the document byte for byte.
#[test]
fn propose_checks_the_grid_and_undo_restores_the_document() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let mut h = History::new(door);
    let off = Length::from_nanometers(2 * IN + 1);
    let request = Some(StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap: Some(off),
        standoff: None,
        rail_height: None,
        leaf_thickness: None,
    });
    let bad = ProposedAction::Commands {
        commands: vec![style_command(d, request)],
    };
    assert!(matches!(
        propose(&h, &bad),
        Err(ProposeError::Command {
            error: CommandError::OffGrid { .. },
            ..
        })
    ));
    let before = bytes(h.document());
    let good = ProposedAction::Commands {
        commands: vec![style_command(d, hinged(None, None, Some(30)))],
    };
    let p = propose(&h, &good).map_err(|e| e.to_string())?;
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    assert_ne!(bytes(h.document()), before);
    let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
    commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
    assert_eq!(bytes(h.document()), before);
    Ok(())
}

/// The hinge words depend on the swing face: seen from the swing side, the
/// node_a edge is on the right of a door that swings to the left face, and on
/// the left of one that swings to the right face (6.1).
#[test]
fn the_hinge_is_worded_as_seen_from_the_swing_side() {
    let table = [
        (HostEnd::NodeA, WallSide::Left, "right"),
        (HostEnd::NodeB, WallSide::Left, "left"),
        (HostEnd::NodeA, WallSide::Right, "left"),
        (HostEnd::NodeB, WallSide::Right, "right"),
    ];
    for (hinge, swing_to, side) in table {
        assert_eq!(
            hinge_words(hinge, swing_to),
            format!("hinge on the {side} as seen from the swing side")
        );
    }
}

/// The echo says each style, its sources and what it replaces.
#[test]
fn the_echo_describes_each_style() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let echo =
        |before: &Document, c: &crate::command::Command| -> Result<(String, Document), String> {
            let after = apply(before, c).map_err(|e| format!("{e:?}"))?;
            Ok((crate::echo::render(before, &after, c), after))
        };
    let (text, hinged_doc) = echo(
        &door,
        &style_command(d, hinged(Some(HostEnd::NodeB), None, None)),
    )?;
    assert_eq!(
        text,
        "Set the style of the door in W-001 at 6'-0\" from node at (0'-0\", 0'-0\") to a hinged door: \
         hinge on the left as seen from the swing side, swings to the left face (Proposed), \
         90 degrees (Proposed) (was plain)"
    );
    let (text, _) = echo(
        &hinged_doc,
        &style_command(
            d,
            Some(StyleRequest::Garage {
                panel_count: Some(6),
                open_to: None,
            }),
        ),
    )?;
    assert_eq!(
        text,
        "Set the style of the door in W-001 at 6'-0\" from node at (0'-0\", 0'-0\") to a garage door \
         of 6 panels, opening toward the left face (Proposed) (was a hinged door: hinge on the left as seen from the swing side, \
         swings to the left face (Proposed), 90 degrees (Proposed))"
    );
    let (text, _) = echo(&hinged_doc, &style_command(d, Some(barn())))?;
    assert_eq!(
        text,
        "Set the style of the door in W-001 at 6'-0\" from node at (0'-0\", 0'-0\") to a barn door \
         sliding toward the node_b end (Proposed), rail on the left face (Proposed), \
         overlap 0'-2\" (Proposed), standoff 0'-2\" (Proposed), rail 0'-4\" above the head (Proposed), \
         leaf 0'-1 3/4\" thick (Proposed) (was a hinged door: hinge on the left as seen from the swing side, \
         swings to the left face (Proposed), 90 degrees (Proposed))"
    );
    let (text, _) = echo(&hinged_doc, &style_command(d, None))?;
    assert!(text.ends_with("to plain (was a hinged door: hinge on the left as seen from the swing side, swings to the left face (Proposed), 90 degrees (Proposed))"), "{text}");
    Ok(())
}
