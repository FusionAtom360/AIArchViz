use super::*;

fn ceiling_action(elevation: Option<Sourced<Length>>) -> Action {
    Action::CreateCeiling(CreateCeiling {
        storey: id(STOREY),
        boundary: Boundary::Explicit { points: vec![] },
        thickness: None,
        elevation,
    })
}

fn storey_with_ceiling(inches: i64) -> Action {
    Action::SetStorey(SetStorey {
        storey: Some(id(STOREY)),
        name: "Ground".into(),
        elevation: user(0),
        floor_to_floor: user(144),
        default_ceiling_height: user(inches),
    })
}

#[test]
fn a_ceiling_without_an_elevation_follows_the_storey_default() -> Result<(), String> {
    let doc = build(vec![
        set_storey(None, "Ground"),
        ceiling_action(None),
        ceiling_action(Some(user(100))),
    ])?;
    let (follows, fixed) = (id(1), id(2));
    let after = apply(&doc, &command(3, storey_with_ceiling(120))).map_err(|e| e.to_string())?;
    let at = |d: &Document, c: Uuid| d.ceilings.get(&c).and_then(|x| d.ceiling_elevation(x));
    assert_eq!(at(&after, follows).map(|e| e.value), Some(len(120)));
    assert_eq!(
        at(&after, follows).map(|e| e.source),
        Some(Source::Proposed)
    );
    assert_eq!(at(&after, fixed), at(&doc, fixed));
    assert_eq!(at(&after, fixed).map(|e| e.value), Some(len(100)));
    assert_eq!(
        at(&after, fixed).map(|e| e.source),
        Some(Source::UserStated)
    );
    assert_eq!(after.ceilings.get(&follows), doc.ceilings.get(&follows));
    Ok(())
}

#[test]
fn undoing_a_default_height_change_restores_the_document_exactly() -> Result<(), String> {
    use crate::canonical::to_canonical_json;
    use crate::proposal::commit;
    let doc = build(vec![set_storey(None, "Ground"), ceiling_action(None)])?;
    let mut h = History::new(doc);
    let before = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![command(2, storey_with_ceiling(120))],
        },
    )
    .map_err(|e| e.to_string())?;
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
    commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
    let after = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
    assert_eq!(after, before);
    Ok(())
}

fn lean_to(ledger: Option<Reference>, slope: Option<Direction>) -> Action {
    let p = |x, y| Point {
        x: len(x),
        y: len(y),
    };
    Action::CreateRoof(CreateRoof {
        storey: id(STOREY),
        footprint: Boundary::Explicit {
            points: vec![p(0, -60), p(120, -60), p(120, -2), p(0, -2)],
        },
        slope_direction: slope,
        high_edge_height: Some(user(108)),
        low_edge_height: Some(user(96)),
        pitch: None,
        ledger,
        overhang: None,
        thickness: None,
        fascia_depth: None,
        material_slots: BTreeMap::new(),
    })
}

#[test]
fn a_ledger_roof_takes_its_slope_from_the_wall() -> Result<(), String> {
    let mut actions = room();
    actions.truncate(TYPE);
    let doc = build(actions)?;
    let ledger = Some(Reference::WallFace {
        wall: id(SOUTH),
        side: WallSide::Right,
        boundary: 0,
    });
    let c = command(40, lean_to(ledger, None));
    let after = apply(&doc, &c).map_err(|e| e.to_string())?;
    let d = derive(after).map_err(|e| format!("{e:?}"))?.document;
    let r = d.roofs.get(&id(40)).ok_or("no roof")?;
    assert_eq!(
        (r.slope_direction.value, r.slope_direction.source),
        (Direction::NegY, Source::Derived)
    );
    assert!(matches!(
        apply(&doc, &command(41, lean_to(ledger, Some(Direction::NegY)))),
        Err(CommandError::InvalidArguments(_))
    ));
    assert!(matches!(
        apply(&doc, &command(42, lean_to(None, None))),
        Err(CommandError::InvalidArguments(_))
    ));
    Ok(())
}

/// T-228, Q-91 (b): a roof given neither a pitch nor a low edge takes the
/// catalog 3:12 as Proposed; stating either one leaves no Proposed item.
#[test]
fn a_roof_with_no_pitch_and_no_low_edge_takes_the_catalog_pitch() -> Result<(), String> {
    let doc = build(room())?;
    let make = |n: usize, low: bool, pitch: bool| -> Result<Document, String> {
        let Action::CreateRoof(mut r) = lean_to(None, Some(Direction::NegY)) else {
            return Err("not a roof".into());
        };
        r.low_edge_height = low.then(|| user(96));
        r.pitch = pitch.then_some(Sourced {
            value: Pitch { rise: 1, run: 2 },
            source: Source::UserStated,
        });
        let after = apply(&doc, &command(n, Action::CreateRoof(r))).map_err(|e| e.to_string())?;
        Ok(derive(after).map_err(|e| format!("{e:?}"))?.document)
    };
    let pitch_items = |d: &Document| -> Result<usize, String> {
        Ok(crate::params::required_parameters(d)
            .map_err(|e| e.to_string())?
            .iter()
            .filter(|p| p.collection == "roofs" && p.field == "/pitch")
            .count())
    };
    let d = make(130, false, false)?;
    let r = d.roofs.get(&id(130)).ok_or("no roof")?;
    assert_eq!(
        r.pitch,
        Some(Sourced {
            value: Pitch { rise: 3, run: 12 },
            source: Source::Proposed
        })
    );
    // A 58 in run at 3:12 drops 14.5 in below the stated 108 in high edge.
    let g = crate::roof::roof_geometry(&d, id(130)).map_err(|e| e.to_string())?;
    assert_eq!(
        g.low_height,
        Some(Length::from_nanometers(2_374_900_000)) // 93 1/2 in
    );
    assert_eq!(pitch_items(&d)?, 1);
    let proposed = crate::params::proposed_items(&d).map_err(|e| e.to_string())?;
    assert!(proposed.iter().any(|p| p.field == "/pitch"));
    assert!(
        crate::params::required_parameters(&d)
            .map_err(|e| e.to_string())?
            .iter()
            .all(|p| p.reason != crate::params::Reason::Missing)
    );
    // A stated pitch or a stated low edge: no Proposed pitch.
    for (n, low, pitch) in [(131, false, true), (132, true, false)] {
        let d = make(n, low, pitch)?;
        assert_eq!(pitch_items(&d)?, 0, "{n}");
    }
    let d = make(132, true, false)?;
    assert_eq!(d.roofs.get(&id(132)).ok_or("no roof")?.pitch, None);
    Ok(())
}

/// DEC-6, Q-68: a wall may follow an existing roof; a roof with a pitch
/// and a low edge may leave its high edge to be derived; a slab from
/// spaces needs at least one existing space (DEC-5).
#[test]
fn roof_tops_derived_high_edges_and_slabs_from_spaces() -> Result<(), String> {
    let doc = build(room())?;
    let ghost = Uuid::from_bytes([0xEE; 16]);
    let roof = id(SPACE + 2);
    let follow = |top: Uuid| {
        Action::CreateWall(CreateWall {
            storey: id(STOREY),
            node_a: id(SW),
            node_b: id(NE),
            direction: Direction::PosX,
            function: Function::New,
            layers: None,
            left_extent: None,
            base_offset: None,
            top: Some(WallTop::Roof { roof: top }),
            join_priority: None,
        })
    };
    assert_eq!(
        apply(&doc, &command(120, follow(ghost))),
        Err(CommandError::UnknownEntity(ghost))
    );
    let after = apply(&doc, &command(121, follow(roof))).map_err(|e| e.to_string())?;
    assert_eq!(
        after.walls.get(&id(121)).map(|w| w.top.clone()),
        Some(WallTop::Roof { roof })
    );

    let Action::CreateRoof(mut r) = lean_to(None, Some(Direction::NegY)) else {
        return Err("not a roof".into());
    };
    r.high_edge_height = None;
    r.pitch = Some(Sourced {
        value: Pitch { rise: 1, run: 2 },
        source: Source::UserStated,
    });
    let after =
        apply(&doc, &command(122, Action::CreateRoof(r.clone()))).map_err(|e| e.to_string())?;
    let d = derive(after).map_err(|e| format!("{e:?}"))?.document;
    let made = d.roofs.get(&id(122)).ok_or("no roof")?;
    // A 58 in run at 1:2 rises 29 in above the stated 96 in low edge.
    assert_eq!(
        made.high_edge_height,
        Sourced {
            value: len(125),
            source: Source::Derived
        }
    );
    r.pitch = None;
    assert!(matches!(
        apply(&doc, &command(123, Action::CreateRoof(r))),
        Err(CommandError::InvalidArguments(_))
    ));

    let slab = |spaces: Vec<Uuid>| {
        Action::CreateSlab(CreateSlab {
            storey: id(STOREY),
            boundary: Boundary::FromSpaces { spaces },
            thickness: None,
            elevation: None,
        })
    };
    assert!(matches!(
        apply(&doc, &command(124, slab(vec![]))),
        Err(CommandError::InvalidArguments(_))
    ));
    assert_eq!(
        apply(&doc, &command(125, slab(vec![id(SPACE), ghost]))),
        Err(CommandError::UnknownEntity(ghost))
    );
    assert!(apply(&doc, &command(126, slab(vec![id(SPACE)]))).is_ok());
    Ok(())
}
