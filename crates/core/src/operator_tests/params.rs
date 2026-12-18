//! Parameter checking and defaults of the operators.

use super::*;

#[test]
fn defaults_are_proposed_and_given_values_are_not() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    let c = cmd(
        1,
        apply_op("baseboard", params(&[("height", length(6))]), &[a]),
    );
    let after = apply(&doc, &c)?;
    let f = after.features.get(&feature_id(&c)).ok_or("no feature")?;
    assert_eq!(f.operator, "baseboard");
    assert_eq!(f.version, 1);
    assert_eq!(f.targets, vec![a]);
    assert_eq!(
        f.proposed,
        vec!["side".to_string(), "thickness".to_string()]
    );
    assert_eq!(f.parameters.get("height"), Some(&length(6)));
    assert_eq!(f.parameters.get("side"), Some(&text("both")));
    assert_eq!(
        f.parameters.get("thickness"),
        Some(&PropertyValue::Length(l(3 * IN / 4)))
    );
    // A covering is Proposed-marked only through its feature; it carries
    // the stored height.
    let cover = after
        .coverings
        .get(&Uuid::derive(a, "baseboard", "left:0"))
        .ok_or("no covering")?;
    assert_eq!(cover.kind, CoveringKind::Baseboard);
    assert_eq!(cover.height, l(6 * IN));
    assert_eq!(cover.bottom, l(0));
    assert_eq!(cover.material, None);
    assert_eq!(
        cover.host,
        CoveringHost::Wall {
            wall: a,
            side: WallSide::Left,
            face: l(118 * IN),
            start: l(0),
            end: l(96 * IN),
        }
    );
    Ok(())
}

fn refused(doc: &Document, action: Action) -> Result<String, Box<dyn Error>> {
    match apply(doc, &cmd(1, action)) {
        Err(CommandError::InvalidArguments(m)) => Ok(m),
        other => Err(format!("expected InvalidArguments, got {other:?}").into()),
    }
}

/// Parameters are checked against the operator's schema.
#[test]
fn parameters_are_checked_against_the_schema() -> Res {
    let (doc, [a, _, _], space, slab, kind) = room_doc()?;
    let bad = |action: Action, needle: &str| -> Res {
        let m = refused(&doc, action)?;
        assert!(m.contains(needle), "{m:?} lacks {needle:?}");
        Ok(())
    };
    bad(
        apply_op("shell", Properties::new(), &[a]),
        "unknown operator",
    )?;
    bad(
        apply_op("baseboard", params(&[("color", text("red"))]), &[a]),
        "no parameter \"color\"",
    )?;
    bad(
        apply_op(
            "baseboard",
            params(&[("height", PropertyValue::Integer(4))]),
            &[a],
        ),
        "height must be a length",
    )?;
    bad(
        apply_op("baseboard", params(&[("height", length(0))]), &[a]),
        "height must be more than zero",
    )?;
    bad(
        apply_op("baseboard", params(&[("side", text("top"))]), &[a]),
        "side must be one of",
    )?;
    bad(
        apply_op("baseboard", params(&[("material", text("nope"))]), &[a]),
        "material",
    )?;
    bad(
        apply_op(
            "baseboard",
            params(&[("material", text(&a.to_string()))]),
            &[a],
        ),
        "material",
    )?;
    bad(
        apply_op("baseboard", Properties::new(), &[]),
        "at least one target",
    )?;
    bad(
        apply_op("baseboard", Properties::new(), &[slab]),
        "targets walls",
    )?;
    bad(
        apply_op("floor_finish", Properties::new(), &[a]),
        "targets slabs",
    )?;
    bad(
        apply_op("ceiling_light_grid", Properties::new(), &[space]),
        "fixture is required",
    )?;
    bad(
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&a.to_string()))]),
            &[space],
        ),
        "fixture",
    )?;
    bad(
        apply_op(
            "ceiling_light_grid",
            params(&[
                ("fixture", text(&kind.to_string())),
                ("kelvin", PropertyValue::Integer(0)),
            ]),
            &[space],
        ),
        "kelvin",
    )?;
    bad(
        Action::ApplyOperator(ApplyOperator {
            operator: "baseboard".into(),
            version: 2,
            parameters: Properties::new(),
            targets: vec![a],
        }),
        "version",
    )?;
    // A second feature of the same operator on the same target.
    let once = apply(
        &doc,
        &cmd(2, apply_op("baseboard", Properties::new(), &[a])),
    )?;
    let m = refused(&once, apply_op("baseboard", Properties::new(), &[a]))?;
    assert!(m.contains("already"), "{m}");
    // Unknown target and unknown feature.
    assert_eq!(
        apply(
            &doc,
            &cmd(3, apply_op("baseboard", Properties::new(), &[uid(99, 99)]))
        ),
        Err(CommandError::UnknownEntity(uid(99, 99)))
    );
    assert_eq!(
        apply(
            &doc,
            &cmd(
                4,
                Action::RemoveOperator(RemoveOperator {
                    feature: uid(99, 98)
                })
            )
        ),
        Err(CommandError::UnknownEntity(uid(99, 98)))
    );
    Ok(())
}

/// A user-stated length that is off the 1/16 in grid is refused (5.3).
#[test]
fn an_off_grid_parameter_is_refused() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    let history = History::new(doc);
    let c = cmd(
        1,
        apply_op(
            "baseboard",
            params(&[("height", PropertyValue::Length(l(4 * IN + 1)))]),
            &[a],
        ),
    );
    match propose(&history, &ProposedAction::Commands { commands: vec![c] }) {
        Err(ProposeError::Command {
            error: CommandError::OffGrid { argument, .. },
            ..
        }) => assert_eq!(argument, "/args/parameters/height"),
        other => return Err(format!("expected OffGrid, got {:?}", other.map(|_| ())).into()),
    }
    Ok(())
}
