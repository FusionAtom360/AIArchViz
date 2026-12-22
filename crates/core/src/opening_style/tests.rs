//! Tests of SetOpeningStyle and SetOpeningSwing (DEC-61, T-550).

use super::*;
use crate::canonical::{from_canonical_json, to_canonical_json};
use crate::command::tests::{cmd, uid, with_wall};
use crate::command::{Action, CommandError, CreateOpening, DimensionTarget, apply};
use crate::document::{Axis, OpeningEdge, OpeningKind, Reference};
use crate::log::History;
use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
use proptest::prelude::*;

const IN: i64 = 25_400_000;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * IN)
}

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// The 20 ft wall with an opening of `kind` 6 ft from its node a. Returns the
/// document and the opening.
fn opening_doc(kind: OpeningKind) -> Result<(Document, Uuid), String> {
    let (doc, wall, a) = with_wall();
    let create = cmd(
        50,
        Action::CreateOpening(CreateOpening {
            kind,
            host: wall,
            reference: Reference::Node { node: a },
            anchor: OpeningEdge::Start,
            offset: stated(inches(72)),
            width: None,
            height: None,
            sill: None,
            centered: false,
        }),
    );
    let doc = apply(&doc, &create).map_err(|e| format!("{e:?}"))?;
    let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
    let id = doc.openings.keys().next().copied().ok_or("no opening")?;
    Ok((doc, id))
}

fn style_command(opening: Uuid, style: Option<StyleRequest>) -> crate::command::Command {
    cmd(
        1,
        Action::SetOpeningStyle(SetOpeningStyle { opening, style }),
    )
}

fn swing_command(
    opening: Uuid,
    hinge: Option<HostEnd>,
    swing_to: Option<WallSide>,
    swing_angle: Option<u32>,
) -> crate::command::Command {
    cmd(
        2,
        Action::SetOpeningSwing(SetOpeningSwing {
            opening,
            hinge,
            swing_to,
            swing_angle,
        }),
    )
}

fn hinged(
    hinge: Option<HostEnd>,
    swing_to: Option<WallSide>,
    swing_angle: Option<u32>,
) -> Option<StyleRequest> {
    Some(StyleRequest::Hinged {
        hinge,
        swing_to,
        swing_angle,
    })
}

fn barn() -> StyleRequest {
    StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap: None,
        standoff: None,
        rail_height: None,
        leaf_thickness: None,
    }
}

fn style_of(doc: &Document, id: Uuid) -> Result<Option<OpeningStyle>, String> {
    doc.openings
        .get(&id)
        .map(|o| o.style.clone())
        .ok_or_else(|| "opening gone".to_string())
}

fn invalid(r: Result<Document, CommandError>) -> bool {
    matches!(r, Err(CommandError::InvalidArguments(_)))
}

/// Done when: a style is refused on a kind it does not fit.
#[test]
fn a_style_is_refused_on_a_kind_it_does_not_fit() -> Result<(), String> {
    let door_styles = [
        hinged(None, None, None),
        Some(StyleRequest::Garage {
            panel_count: None,
            open_to: None,
        }),
        Some(barn()),
    ];
    let (window, w) = opening_doc(OpeningKind::Window)?;
    for style in door_styles.clone() {
        assert!(
            invalid(apply(&window, &style_command(w, style.clone()))),
            "{style:?}"
        );
    }
    let (door, d) = opening_doc(OpeningKind::Door)?;
    assert!(invalid(apply(
        &door,
        &style_command(d, Some(StyleRequest::Slider2))
    )));
    let (plain, p) = opening_doc(OpeningKind::Opening)?;
    for style in door_styles.into_iter().chain([Some(StyleRequest::Slider2)]) {
        assert!(
            invalid(apply(&plain, &style_command(p, style.clone()))),
            "{style:?}"
        );
    }
    // The fitting ones are accepted, and a style can always be cleared.
    for (doc, id, style) in [
        (&window, w, Some(StyleRequest::Slider2)),
        (&door, d, hinged(None, None, None)),
        (&door, d, Some(barn())),
        (&plain, p, None),
    ] {
        assert!(
            apply(doc, &style_command(id, style.clone())).is_ok(),
            "{style:?}"
        );
    }
    Ok(())
}

/// Done when: a hinged door whose swing angle is not within 1 to 180 degrees
/// is refused, by either command.
#[test]
fn a_swing_angle_outside_1_to_180_is_refused() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let hinged_door =
        apply(&door, &style_command(d, hinged(None, None, None))).map_err(|e| format!("{e:?}"))?;
    for angle in [0, 181, 360, u32::MAX] {
        assert!(
            invalid(apply(
                &door,
                &style_command(d, hinged(None, None, Some(angle)))
            )),
            "{angle}"
        );
        assert!(
            invalid(apply(
                &hinged_door,
                &swing_command(d, None, None, Some(angle))
            )),
            "{angle}"
        );
    }
    for angle in [1, 90, 180] {
        let styled = apply(&door, &style_command(d, hinged(None, None, Some(angle))))
            .map_err(|e| format!("{e:?}"))?;
        let swung = apply(&hinged_door, &swing_command(d, None, None, Some(angle)))
            .map_err(|e| format!("{e:?}"))?;
        for doc in [styled, swung] {
            assert!(matches!(
                style_of(&doc, d)?,
                Some(OpeningStyle::Hinged { swing_angle, .. }) if swing_angle == stated(angle)
            ));
        }
    }
    Ok(())
}

#[test]
fn panel_counts_and_barn_lengths_are_checked() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    for count in [0, 1, 9, 100] {
        let style = Some(StyleRequest::Garage {
            panel_count: Some(count),
            open_to: None,
        });
        assert!(invalid(apply(&door, &style_command(d, style))), "{count}");
    }
    for count in [2, 4, 8] {
        let style = Some(StyleRequest::Garage {
            panel_count: Some(count),
            open_to: None,
        });
        assert!(apply(&door, &style_command(d, style)).is_ok(), "{count}");
    }
    for which in 0..3 {
        let bad = Some(inches(-1));
        let request = StyleRequest::Barn {
            slide_toward: None,
            mount_face: None,
            overlap: if which == 0 { bad } else { None },
            standoff: if which == 1 { bad } else { None },
            rail_height: if which == 2 { bad } else { None },
            leaf_thickness: None,
        };
        assert!(
            invalid(apply(&door, &style_command(d, Some(request)))),
            "{which}"
        );
    }
    Ok(())
}

/// Done when: every default is Proposed, from the catalog (6.4).
#[test]
fn defaults_are_proposed_catalog_values() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let style = |request| -> Result<Option<OpeningStyle>, String> {
        let doc = apply(&door, &style_command(d, Some(request))).map_err(|e| format!("{e:?}"))?;
        style_of(&doc, d)
    };
    assert_eq!(
        style(StyleRequest::Hinged {
            hinge: None,
            swing_to: None,
            swing_angle: None
        })?,
        Some(OpeningStyle::Hinged {
            hinge: proposed(HostEnd::NodeA),
            swing_to: proposed(WallSide::Left),
            swing_angle: proposed(90),
        })
    );
    assert_eq!(
        style(StyleRequest::Garage {
            panel_count: None,
            open_to: None,
        })?,
        Some(OpeningStyle::Garage {
            panel_count: proposed(4),
            open_to: proposed(WallSide::Left),
        })
    );
    assert_eq!(
        style(barn())?,
        Some(OpeningStyle::Barn {
            slide_toward: proposed(HostEnd::NodeB),
            mount_face: proposed(WallSide::Left),
            overlap: proposed(inches(2)),
            standoff: proposed(inches(2)),
            rail_height: proposed(inches(4)),
            leaf_thickness: Some(proposed(crate::defaults::BARN_LEAF_THICKNESS)),
        })
    );
    let (window, w) = opening_doc(OpeningKind::Window)?;
    let doc = apply(&window, &style_command(w, Some(StyleRequest::Slider2)))
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(style_of(&doc, w)?, Some(OpeningStyle::Slider2));
    Ok(())
}

/// A named field is UserStated; one left out keeps its value when the style
/// is the same and takes the default when it is not.
#[test]
fn named_fields_are_stated_and_the_rest_are_kept_or_defaulted() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let first = apply(
        &door,
        &style_command(d, hinged(Some(HostEnd::NodeB), None, Some(45))),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        style_of(&first, d)?,
        Some(OpeningStyle::Hinged {
            hinge: stated(HostEnd::NodeB),
            swing_to: proposed(WallSide::Left),
            swing_angle: stated(45),
        })
    );
    // The same style again, naming the swing face only: the rest stay.
    let second = apply(
        &first,
        &style_command(d, hinged(None, Some(WallSide::Right), None)),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        style_of(&second, d)?,
        Some(OpeningStyle::Hinged {
            hinge: stated(HostEnd::NodeB),
            swing_to: stated(WallSide::Right),
            swing_angle: stated(45),
        })
    );
    // A different style starts from the defaults.
    let third = apply(
        &second,
        &style_command(
            d,
            Some(StyleRequest::Garage {
                panel_count: None,
                open_to: None,
            }),
        ),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        style_of(&third, d)?,
        Some(OpeningStyle::Garage {
            panel_count: proposed(4),
            open_to: proposed(WallSide::Left),
        })
    );
    // None makes it plain again.
    let plain = apply(&third, &style_command(d, None)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(style_of(&plain, d)?, None);
    Ok(())
}

#[test]
fn a_swing_changes_only_the_fields_it_names() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    let door =
        apply(&door, &style_command(d, hinged(None, None, None))).map_err(|e| format!("{e:?}"))?;
    let swung = apply(
        &door,
        &swing_command(d, Some(HostEnd::NodeB), None, Some(120)),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        style_of(&swung, d)?,
        Some(OpeningStyle::Hinged {
            hinge: stated(HostEnd::NodeB),
            swing_to: proposed(WallSide::Left),
            swing_angle: stated(120),
        })
    );
    let mut expect = door.clone();
    if let Some(o) = expect.openings.get_mut(&d) {
        o.style = style_of(&swung, d)?;
    }
    assert_eq!(swung, expect, "nothing but the style changed");
    Ok(())
}

#[test]
fn a_swing_is_refused_unless_the_opening_is_a_hinged_door() -> Result<(), String> {
    let (door, d) = opening_doc(OpeningKind::Door)?;
    // No style, then a garage door and a barn door.
    assert!(invalid(apply(
        &door,
        &swing_command(d, None, None, Some(45))
    )));
    for style in [
        Some(StyleRequest::Garage {
            panel_count: None,
            open_to: None,
        }),
        Some(barn()),
    ] {
        let styled = apply(&door, &style_command(d, style)).map_err(|e| format!("{e:?}"))?;
        assert!(invalid(apply(
            &styled,
            &swing_command(d, None, None, Some(45))
        )));
    }
    // A hinged door given nothing to change.
    let hinged_door =
        apply(&door, &style_command(d, hinged(None, None, None))).map_err(|e| format!("{e:?}"))?;
    assert!(invalid(apply(
        &hinged_door,
        &swing_command(d, None, None, None)
    )));
    let missing = swing_command(uid(99), None, None, Some(45));
    assert!(matches!(
        apply(&hinged_door, &missing),
        Err(CommandError::UnknownEntity(_))
    ));
    let missing = style_command(uid(99), None);
    assert!(matches!(
        apply(&hinged_door, &missing),
        Err(CommandError::UnknownEntity(_))
    ));
    Ok(())
}

mod stored;

proptest! {
    /// Any request on a door is applied or refused with a message, never a
    /// panic; an applied hinged angle is in range, and nothing but the style
    /// changes.
    #[test]
    fn any_hinged_request_is_applied_or_refused(
        hinge in proptest::option::of(any::<bool>()),
        face in proptest::option::of(any::<bool>()),
        angle in proptest::option::of(0u32..400),
    ) {
        let (door, d) = opening_doc(OpeningKind::Door).map_err(TestCaseError::fail)?;
        let end = |b: bool| if b { HostEnd::NodeA } else { HostEnd::NodeB };
        let side = |b: bool| if b { WallSide::Left } else { WallSide::Right };
        let request = hinged(hinge.map(end), face.map(side), angle);
        let result = apply(&door, &style_command(d, request));
        let in_range = angle.is_none_or(|a| SWING_ANGLES.contains(&a));
        prop_assert_eq!(result.is_ok(), in_range);
        if let Ok(doc) = result {
            let mut expect = door.clone();
            if let Some(o) = expect.openings.get_mut(&d) {
                o.style = style_of(&doc, d).map_err(TestCaseError::fail)?;
            }
            prop_assert_eq!(doc, expect);
        }
    }
}

mod thickness;
