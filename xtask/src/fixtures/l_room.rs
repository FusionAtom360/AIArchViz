use super::*;

/// The L-room (5.4, Q-54): the room of T-119's tests, rebuilt through the
/// CLI and fully dimensioned from fiducial F-A. Wall centerlines (0,0)
/// (240,0) (240,96) (96,96) (96,180) (0,180) in inches, so the arms
/// differ; 6 in walls; a door, a window and a plain opening; a slab out to
/// the walls' exterior faces (DEC-5), a ceiling and a 2:12 shed roof
/// bearing on the walls (Q-68): its footprint is the walls' exterior
/// outline, its underside 120 in at the low side with the high edge from
/// the pitch, and every wall follows it (DEC-6); fiducials F-A to F-D; a
/// marker box raised 36 in.
pub fn l_room() -> Result<String, String> {
    let mut s = Script::new("L-room")?;
    let storey = s.storey(stated(108))?;
    let fa = s.datum("F-A", 0, 0)?;
    s.datum("F-B", 240, 0)?;
    s.datum("F-C", 240, 96)?;
    s.datum("F-D", 0, 180)?;
    let core = s.material("6 in wall")?;
    let corners = [(0, 0), (240, 0), (240, 96), (96, 96), (96, 180), (0, 180)];
    let mut n = Vec::new();
    for (x, y) in corners {
        n.push(s.node(x, y)?);
    }
    // The room, its roof and the walls following the roof in one apply:
    // the roof's footprint comes from the room, which the walls enclose.
    let (space, roof) = (s.id_ahead(0), s.id_ahead(1));
    let spec = WallSpec {
        storey,
        layers: vec![Layer {
            material: core,
            thickness: stated(6),
            core: true,
        }],
        left_extent: stated(3),
        top: Some(WallTop::Roof { roof }),
    };
    let directions = [
        Direction::PosX,
        Direction::PosY,
        Direction::NegX,
        Direction::PosY,
        Direction::NegX,
        Direction::NegY,
    ];
    let mut batch = vec![
        Action::CreateSpace(CreateSpace {
            storey,
            name: "Room".into(),
            seed: pt(48, 48),
            finishes: None,
        }),
        Action::CreateRoof(CreateRoof {
            storey,
            footprint: Boundary::FromSpaces {
                spaces: vec![space],
            },
            slope_direction: Some(Direction::NegY),
            high_edge_height: None,
            low_edge_height: Some(stated(120)),
            pitch: Some(Sourced {
                value: Pitch { rise: 2, run: 12 },
                source: Source::UserStated,
            }),
            ledger: None,
            overhang: Some(Overhang {
                pos_x: stated(12),
                neg_x: stated(12),
                pos_y: stated(12),
                neg_y: stated(12),
            }),
            thickness: Some(stated(6)),
            fascia_depth: Some(stated(6)),
            material_slots: BTreeMap::new(),
        }),
    ];
    for (i, d) in directions.into_iter().enumerate() {
        batch.push(spec.action(n[i], n[(i + 1) % 6], d, Function::New, 0));
    }
    let ids = s.apply_all(batch)?;
    if ids[..2] != [space, roof] {
        return Err("the room and roof ids were mispredicted".into());
    }
    let w = ids[2..].to_vec();
    s.distance(datum_ref(fa), node_ref(n[0]), Axis::X, 0)?;
    s.distance(datum_ref(fa), node_ref(n[0]), Axis::Y, 0)?;
    s.distance(node_ref(n[0]), node_ref(n[1]), Axis::X, 240)?;
    s.distance(node_ref(n[0]), node_ref(n[3]), Axis::X, 96)?;
    s.distance(node_ref(n[0]), node_ref(n[2]), Axis::Y, 96)?;
    s.distance(node_ref(n[0]), node_ref(n[5]), Axis::Y, 180)?;
    for (kind, host, offset, width, height, sill) in [
        (OpeningKind::Door, 0usize, 48, 36, 80, 0),
        (OpeningKind::Window, 1, 24, 48, 36, 36),
        (OpeningKind::Opening, 5, 60, 30, 84, 0),
    ] {
        opening(
            &mut s,
            OpeningSpec {
                kind,
                host: w[host],
                reference: node_ref(n[host]),
                anchor: OpeningEdge::Start,
                offset,
                width,
                height,
                sill,
            },
        )?;
    }
    s.slab(storey, vec![space], Some(stated(4)))?;
    s.apply(Action::CreateCeiling(CreateCeiling {
        storey,
        boundary: Boundary::FromSpace { space },
        thickness: Some(Sourced {
            value: Length::from_nanometers(IN / 2),
            source: Source::UserStated,
        }),
        elevation: Some(stated(108)),
    }))?;
    let marker = s.box_type("Marker", (12, 6, 10), Authority::UserStatedExact)?;
    s.place(storey, marker, (200, 40), 0, Source::UserStated, 36)?;
    Ok(s.text())
}
