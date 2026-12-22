use super::*;

#[test]
fn bad_arguments_are_errors_not_panics() -> Result<(), String> {
    let doc = build(room())?;
    let ghost = Uuid::from_bytes([0xEE; 16]);
    let attempt = |i: usize, a: Action| apply(&doc, &command(100 + i, a));
    let mut w = CreateWall {
        storey: id(STOREY),
        node_a: id(SW),
        node_b: ghost,
        direction: Direction::PosX,
        function: Function::New,
        layers: None,
        left_extent: None,
        base_offset: None,
        top: None,
        join_priority: None,
    };
    assert_eq!(
        attempt(1, Action::CreateWall(w.clone())),
        Err(CommandError::UnknownEntity(ghost))
    );
    w.node_b = id(SW);
    assert!(matches!(
        attempt(2, Action::CreateWall(w.clone())),
        Err(CommandError::InvalidArguments(_))
    ));
    w.node_b = id(NE);
    w.layers = Some(vec![Layer {
        material: ghost,
        thickness: user(4),
        core: true,
    }]);
    assert!(matches!(
        attempt(3, Action::CreateWall(w.clone())),
        Err(CommandError::InvalidArguments(_))
    ));
    w.left_extent = Some(user(2));
    assert_eq!(
        attempt(4, Action::CreateWall(w.clone())),
        Err(CommandError::UnknownEntity(ghost))
    );
    w.layers = Some(Vec::new());
    assert!(matches!(
        attempt(5, Action::CreateWall(w)),
        Err(CommandError::InvalidArguments(_))
    ));
    let mut stated = AddConstraint {
        kind: ConstraintKind::Distance {
            a: at(SW),
            b: at(SE),
            axis: Axis::X,
            value: len(120),
            tolerance: Some(len(1)),
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    };
    assert!(matches!(
        attempt(6, Action::AddConstraint(stated.clone())),
        Err(CommandError::InvalidArguments(_))
    ));
    stated.kind = ConstraintKind::Equal {
        first: id(MEASURED),
        second: ghost,
    };
    assert_eq!(
        attempt(7, Action::AddConstraint(stated.clone())),
        Err(CommandError::UnknownEntity(ghost))
    );
    let align = command(
        8,
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Align {
                a: at(SW),
                b: at(NW),
                axis: Axis::X,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        }),
    );
    let with_align = apply(&doc, &align).map_err(|e| e.to_string())?;
    stated.kind = ConstraintKind::Equal {
        first: id(MEASURED),
        second: Uuid::derive(align.idempotency_key, "command", "0"),
    };
    assert!(matches!(
        apply(&with_align, &command(9, Action::AddConstraint(stated))),
        Err(CommandError::InvalidArguments(_))
    ));
    assert_eq!(
        attempt(
            10,
            distance(
                Reference::Datum { datum: ghost },
                at(SW),
                Axis::X,
                len(1),
                Source::UserStated
            )
        ),
        Err(CommandError::UnknownEntity(ghost))
    );
    let item = PlaceOccurrence {
        storey: id(STOREY),
        element_type: ghost,
        placement: Placement::CeilingMounted {
            x: user(1),
            y: user(1),
            rotation: Default::default(),
        },
        clearance: None,
        fixed: false,
        overlap_allowed: false,
        light: None,
    };
    assert_eq!(
        attempt(11, Action::PlaceOccurrence(item)),
        Err(CommandError::UnknownEntity(ghost))
    );
    let flat = CreateElementType {
        name: "Flat".into(),
        declared_dimensions: DeclaredDimensions {
            width: len(1),
            depth: len(0),
            height: len(1),
            authority: Authority::UserStatedExact,
        },
        fidelity: None,
        properties: Properties::new(),
        source: String::new(),
        license: String::new(),
    };
    assert!(matches!(
        attempt(12, Action::CreateElementType(flat)),
        Err(CommandError::InvalidArguments(_))
    ));
    assert_eq!(
        attempt(
            13,
            Action::CreateSlab(CreateSlab {
                storey: id(STOREY),
                boundary: Boundary::FromSpace { space: ghost },
                thickness: None,
                elevation: None,
            })
        ),
        Err(CommandError::UnknownEntity(ghost))
    );
    assert_eq!(
        attempt(
            14,
            Action::CreateSpace(CreateSpace {
                storey: ghost,
                name: "Nowhere".into(),
                seed: Point {
                    x: len(1),
                    y: len(1)
                },
                finishes: None,
            })
        ),
        Err(CommandError::UnknownEntity(ghost))
    );
    Ok(())
}

#[test]
fn every_creation_collides_with_its_own_earlier_result() -> Result<(), String> {
    let doc = build(room())?;
    // Index 0 is SetStorey, which updates rather than creates.
    for (i, c) in room_commands().into_iter().enumerate().skip(1) {
        assert!(
            matches!(apply(&doc, &c), Err(CommandError::IdCollision(_))),
            "command {i} applied twice"
        );
    }
    Ok(())
}

#[test]
fn new_commands_round_trip_on_the_wire() -> Result<(), String> {
    for c in room_commands() {
        let text = crate::canonical::to_canonical_json(&c).map_err(|e| e.to_string())?;
        let back: Command = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
        assert_eq!(back, c);
    }
    // Optional arguments may be left out entirely.
    let text = format!(
        r#"{{"id":"{}","idempotency_key":"{}","kind":"create_slab","args":{{"storey":"{}","boundary":{{"kind":"from_space","space":"{}"}}}}}}"#,
        id(30),
        id(31),
        id(STOREY),
        id(SPACE)
    );
    let parsed: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert!(matches!(
        parsed.action,
        Action::CreateSlab(CreateSlab {
            thickness: None,
            elevation: None,
            ..
        })
    ));
    Ok(())
}

#[test]
fn constraint_order_does_not_change_the_solution() -> Result<(), String> {
    let solved = |actions: Vec<Action>| -> Result<Vec<(Length, Length)>, String> {
        let d = derive(build(actions)?).map_err(|e| format!("{e:?}"))?;
        Ok(d.document.nodes.values().map(|n| (n.x, n.y)).collect())
    };
    let mut reversed = room();
    reversed[FIRST_DIMENSION..=MEASURED].reverse();
    assert_eq!(solved(room())?, solved(reversed)?);
    Ok(())
}
