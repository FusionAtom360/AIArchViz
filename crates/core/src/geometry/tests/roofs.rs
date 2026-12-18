use super::*;

// DEC-6: walls that follow a roof's underside.

const ROOF: Uuid = Uuid::from_bytes([15; 16]);

/// A 64 x 96 in room on 4 in walls (centerlines, walls counterclockwise
/// so their left faces are inside) under a shed roof sloping +X over the
/// exterior faces, -2 to 66 in: underside 108 in at x = -2 and 96 in at
/// x = 66, so 3/17 in down per inch, rarely on the nanometer grid. Every
/// wall follows the roof; the south wall has a window 20 to 40 in.
fn under_roof() -> Document {
    let mut doc = build(
        &[(1, 0, 0), (2, 64, 0), (3, 64, 96), (4, 0, 96)],
        &[
            (1, spec(1, 2, PosX, &[4], 2, 0)),
            (2, spec(2, 3, PosY, &[4], 2, 0)),
            (3, spec(3, 4, NegX, &[4], 2, 0)),
            (4, spec(4, 1, NegY, &[4], 2, 0)),
        ],
    );
    let p = |x: i64, y: i64| Point {
        x: len(x * IN),
        y: len(y * IN),
    };
    doc.roofs.insert(
        ROOF,
        Roof {
            storey: uid(8, 0),
            footprint: Boundary::Explicit {
                points: vec![p(-2, -2), p(66, -2), p(66, 98), p(-2, 98)],
            },
            slope_direction: Sourced {
                value: PosX,
                source: Source::UserStated,
            },
            high_edge_height: sourced(108 * IN),
            low_edge_height: Some(sourced(96 * IN)),
            pitch: None,
            ledger: None,
            overhang: Overhang {
                pos_x: sourced(12 * IN),
                neg_x: sourced(12 * IN),
                pos_y: sourced(12 * IN),
                neg_y: sourced(12 * IN),
            },
            thickness: sourced(8 * IN),
            fascia_depth: sourced(6 * IN),
            material_slots: Default::default(),
        },
    );
    for w in doc.walls.values_mut() {
        w.top = WallTop::Roof { roof: ROOF };
    }
    put_opening(&mut doc, 1, 1, 20, 20, 24, 36);
    doc
}

/// The underside at x (nm), computed independently: 108 in minus
/// (x + 2 in) x 12 / 68, rounded half to even to the nanometer.
fn underside_at(x: i128) -> i128 {
    let (n, d) = ((x + 2 * i128::from(IN)) * 12, 68);
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    let q = match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    };
    108 * i128::from(IN) - q
}

fn top_edge(p: &WallProfile) -> Vec<(i128, i128)> {
    p.top_edge
        .iter()
        .map(|(u, z)| (i128::from(u.nanometers()), i128::from(z.nanometers())))
        .collect()
}

/// DEC-6: along the slope the top edge is the underside, to the
/// nanometer, at the wall's ends, faces and opening void edges.
#[test]
fn a_wall_along_the_slope_follows_the_underside() -> Result<(), GeometryError> {
    let profiles = wall_profiles(&under_roof())?;
    let south = profiles.get(&wall_id(1)).ok_or(GeometryError::Overflow)?;
    let i = |v: i64| i128::from(v * IN);
    let us: Vec<i128> = top_edge(south).iter().map(|v| v.0).collect();
    // Ends (miters: outer -2, 66; inner 2, 62) and the window's edges.
    assert_eq!(us, vec![i(-2), i(2), i(20), i(40), i(62), i(66)]);
    for (u, z) in top_edge(south) {
        assert_eq!(z, underside_at(u), "at {u}");
    }
    assert_eq!(top_edge(south).first(), Some(&(i(-2), i(108))));
    assert_eq!(top_edge(south).last(), Some(&(i(66), i(96))));
    // The top is the highest point of the edge.
    assert_eq!(i128::from(south.top.nanometers()), i(108));
    // The north wall runs -X: its edge runs from x = 66 down to -2.
    let north = profiles.get(&wall_id(3)).ok_or(GeometryError::Overflow)?;
    let us: Vec<i128> = top_edge(north).iter().map(|v| v.0).collect();
    assert_eq!(us, vec![i(66), i(62), i(2), i(-2)]);
    for (u, z) in top_edge(north) {
        assert_eq!(z, underside_at(u), "at {u}");
    }
    Ok(())
}

/// DEC-6: across the slope the top is level at the underside on the
/// wall's higher face, so no gap opens on either face.
#[test]
fn a_wall_across_the_slope_is_level_at_its_higher_face() -> Result<(), GeometryError> {
    let profiles = wall_profiles(&under_roof())?;
    let i = |v: i64| i128::from(v * IN);
    // East wall: faces at x = 62 and 66; the higher face is 62.
    let east = profiles.get(&wall_id(2)).ok_or(GeometryError::Overflow)?;
    assert!(
        top_edge(east)
            .iter()
            .all(|&(_, z)| z == underside_at(i(62)))
    );
    assert!(underside_at(i(62)) > underside_at(i(66)));
    // West wall: faces at x = -2 and 2; the higher face is -2: 108 in.
    let west = profiles.get(&wall_id(4)).ok_or(GeometryError::Overflow)?;
    assert!(top_edge(west).iter().all(|&(_, z)| z == i(108)));
    assert_eq!(
        top_edge(west).iter().map(|v| v.0).collect::<Vec<_>>(),
        vec![i(98), i(94), i(2), i(-2)]
    );
    Ok(())
}

/// DEC-6: the same document gives the same profiles whatever order its
/// walls were created in.
#[test]
fn roof_tops_do_not_depend_on_wall_order() -> Result<(), GeometryError> {
    let doc = under_roof();
    let mut reversed = doc.clone();
    // Swap ids so the walls are stored, and tie-broken, in reverse.
    reversed.walls = doc
        .walls
        .iter()
        .map(|(id, w)| {
            let n = id.as_bytes()[15];
            (wall_id(5 - n), w.clone())
        })
        .collect();
    for o in reversed.openings.values_mut() {
        o.host = wall_id(4);
    }
    let a = wall_profiles(&doc)?;
    let b = wall_profiles(&reversed)?;
    for n in 1..=4u8 {
        assert_eq!(a.get(&wall_id(n)), b.get(&wall_id(5 - n)), "wall {n}");
    }
    Ok(())
}

/// DEC-6: an opening head at or above a roof-following top is reported.
#[test]
fn an_opening_up_to_a_roof_top_is_reported() -> Result<(), GeometryError> {
    let mut doc = under_roof();
    // The window's head at 60 in fits; raise it to the top at its east
    // edge (x = 40), the lower of its two edges.
    let top_at_40 = underside_at(i128::from(40 * IN));
    if let Some(o) = doc.openings.get_mut(&opening_id(1)) {
        o.height = Sourced {
            value: len(i64::try_from(top_at_40).unwrap_or(0) - 36 * IN),
            source: Source::UserStated,
        };
    }
    assert_eq!(
        opening_violations(&doc, len(0))?,
        vec![OpeningViolation {
            opening: opening_id(1),
            problem: OpeningProblem::AboveTop { by: len(0) },
        }]
    );
    Ok(())
}

/// A roof that is not defined leaves its walls at the storey height;
/// validation reports the roof (RoofDefinition).
#[test]
fn an_undefined_roof_leaves_walls_at_the_storey_top() -> Result<(), GeometryError> {
    let mut doc = under_roof();
    if let Some(r) = doc.roofs.get_mut(&ROOF) {
        r.low_edge_height = None;
    }
    let p = wall_profiles(&doc)?;
    let south = p.get(&wall_id(1)).ok_or(GeometryError::Overflow)?;
    assert!(
        top_edge(south)
            .iter()
            .all(|&(_, z)| z == 120 * i128::from(IN))
    );
    Ok(())
}
