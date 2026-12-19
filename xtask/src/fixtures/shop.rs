use super::*;

/// The client's shop from G-2, as answered in Q-61 to Q-65.
///
/// World: X east, Y north, origin at the shop's south-west exterior corner
/// (datum "SW"). Exterior 216 in E-W by 432 in N-S, 4 in walls, 120 in
/// high. Walls run counterclockwise, so each wall's right face is its
/// exterior face; reference lines are the wall centerlines (left extent 2 in).
/// The east, west and south walls are split where other walls meet them
/// (T joins); exterior walls run through (priority 0), new walls butt.
/// The extension's walls follow its shed roof (DEC-6), whose stated heights
/// are its underside (Q-68). One slab covers the shop and the extension out
/// to the exterior faces (DEC-5).
pub fn shop() -> Result<String, String> {
    let mut s = Script::new("Shop")?;
    let storey = s.storey(proposed(108))?;
    let sw = s.datum("SW", 0, 0)?;
    let existing = s.material("Existing wall")?;
    let new = s.material("New wall")?;
    let spec = |material| WallSpec {
        storey,
        layers: vec![Layer {
            material,
            thickness: stated(4),
            core: true,
        }],
        left_extent: stated(2),
        top: None,
    };
    let (old, fresh) = (spec(existing), spec(new));

    // Starting guesses at the centerline positions the dimensions below
    // give, so that every intermediate state is valid; the dimensions place
    // every node.
    let a = s.node(2, 2)?; // south-west
    let b = s.node(70, 2)?; // new wall 2 meets the south wall
    let c = s.node(214, 2)?; // south-east
    let d = s.node(214, 38)?; // extension south wall meets the east wall
    let e = s.node(214, 118)?; // new wall 1 meets the east wall
    let f = s.node(214, 394)?; // extension north wall meets the east wall
    let g = s.node(214, 430)?; // north-east
    let h = s.node(2, 430)?; // north-west
    let i = s.node(2, 118)?; // new wall 1 meets the west wall
    let j = s.node(70, 118)?; // new wall 2 meets new wall 1
    let k = s.node(278, 38)?; // extension south-east
    let l = s.node(278, 394)?; // extension north-east

    let ex = Function::Existing;
    let south_1 = old.create(&mut s, a, b, Direction::PosX, ex, 0)?;
    let south_2 = old.create(&mut s, b, c, Direction::PosX, ex, 0)?;
    let east_1 = old.create(&mut s, c, d, Direction::PosY, ex, 0)?;
    old.create(&mut s, d, e, Direction::PosY, ex, 0)?;
    let east_3 = old.create(&mut s, e, f, Direction::PosY, ex, 0)?;
    old.create(&mut s, f, g, Direction::PosY, ex, 0)?;
    let north = old.create(&mut s, g, h, Direction::NegX, ex, 0)?;
    let west_1 = old.create(&mut s, h, i, Direction::NegY, ex, 0)?;
    let west_2 = old.create(&mut s, i, a, Direction::NegY, ex, 0)?;
    let nw = Function::New;
    // New wall 1, west to east; its left face is its north face.
    let new_1 = fresh.create(&mut s, i, j, Direction::PosX, nw, 1)?;
    fresh.create(&mut s, j, e, Direction::PosX, nw, 1)?;
    // New wall 2, south to north; its right face is its east face.
    let new_2 = fresh.create(&mut s, b, j, Direction::PosY, nw, 2)?;
    // The extension's shed roof (Q-63) and its walls, counterclockwise,
    // following the roof (DEC-6), in one apply. The roof covers the
    // extension's outline at its walls' exterior faces, with the ledger on
    // the east wall's exterior face: its underside is 108 in there and 96 in
    // at the outer side (Q-68); the ledger edge takes no overhang.
    let roof = s.id_ahead(0);
    let ext = WallSpec {
        top: Some(WallTop::Roof { roof }),
        ..spec(new)
    };
    let ids = s.apply_all(vec![
        Action::CreateRoof(CreateRoof {
            storey,
            footprint: Boundary::Explicit {
                points: vec![pt(216, 36), pt(280, 36), pt(280, 396), pt(216, 396)],
            },
            slope_direction: None,
            high_edge_height: Some(stated(108)),
            low_edge_height: Some(stated(96)),
            pitch: None,
            ledger: Some(outside(east_3)),
            overhang: None,
            thickness: None,
            fascia_depth: None,
            material_slots: BTreeMap::new(),
        }),
        ext.action(d, k, Direction::PosX, nw, 1),
        ext.action(k, l, Direction::PosY, nw, 1),
        ext.action(l, f, Direction::NegX, nw, 1),
    ])?;
    if ids[0] != roof {
        return Err("the roof id was mispredicted".into());
    }
    let (ext_s, ext_e, ext_n) = (ids[1], ids[2], ids[3]);

    // The outline: 18 ft E-W by 36 ft N-S (Q-61), from the datum.
    s.distance(datum_ref(sw), outside(west_2), Axis::X, 0)?;
    s.distance(datum_ref(sw), outside(south_1), Axis::Y, 0)?;
    s.distance(outside(west_2), outside(east_1), Axis::X, 216)?;
    s.distance(outside(south_1), outside(north), Axis::Y, 432)?;
    // New wall 1: north face 312 in south of the north exterior face.
    s.distance(outside(north), inside(new_1), Axis::Y, -312)?;
    // New wall 2: east face 144 in west of the east exterior face.
    s.distance(outside(east_1), outside(new_2), Axis::X, -144)?;
    // The extension: 64 in out, 36 in in from the north and south faces.
    s.distance(outside(east_1), outside(ext_e), Axis::X, 64)?;
    s.distance(outside(north), outside(ext_n), Axis::Y, -36)?;
    s.distance(outside(south_1), outside(ext_s), Axis::Y, 36)?;

    // Openings (Q-62): offsets from the north wall's exterior face to the
    // opening's north edge; west-wall openings run south, so that edge is
    // their start. Centered openings are centered on the 216 in exterior.
    let from_north = outside(north);
    let west = [
        (OpeningKind::Door, west_1, 42, 36, 80, 0),
        (OpeningKind::Window, west_1, 138, 60, 45, 35),
        (OpeningKind::Door, west_2, 323, 32, 80, 0),
        (OpeningKind::Window, west_2, 377, 36, 45, 35),
    ];
    for (kind, host, offset, width, height, sill) in west {
        opening(
            &mut s,
            OpeningSpec {
                kind,
                host,
                reference: from_north,
                anchor: OpeningEdge::Start,
                offset,
                width,
                height,
                sill,
            },
        )?;
    }
    // Garage door: 12 ft wide, 109 in tall, centered: its center is half
    // of 216 in west of the east exterior face (the north wall runs west).
    opening(
        &mut s,
        OpeningSpec {
            kind: OpeningKind::Door,
            host: north,
            reference: outside(east_1),
            anchor: OpeningEdge::Center,
            offset: 108,
            width: 144,
            height: 109,
            sill: 0,
        },
    )?;
    // South window, centered: half of 216 in east of the west exterior face.
    opening(
        &mut s,
        OpeningSpec {
            kind: OpeningKind::Window,
            host: south_2,
            reference: outside(west_2),
            anchor: OpeningEdge::Center,
            offset: 108,
            width: 60,
            height: 45,
            sill: 35,
        },
    )?;
    // The extension door in the east wall (Q-63): its north edge is 103 in
    // south of the north exterior face; the east wall runs north, so that
    // edge is its end.
    opening(
        &mut s,
        OpeningSpec {
            kind: OpeningKind::Door,
            host: east_3,
            reference: from_north,
            anchor: OpeningEdge::End,
            offset: -103,
            width: 48,
            height: 96,
            sill: 0,
        },
    )?;

    // Rooms and floors.
    let shop = s.space(storey, "Shop", pt(108, 300))?;
    let south_west = s.space(storey, "South room west", pt(36, 60))?;
    let south_east = s.space(storey, "South room east", pt(140, 60))?;
    let extension = s.space(storey, "Extension", pt(248, 216))?;
    s.slab(storey, vec![shop, south_west, south_east, extension], None)?;

    // Equipment (Q-64): G-2 sizes where given, otherwise proposed sizes;
    // positions chosen in the large room, proposed, clear of walls, doors
    // and each other. Sizes are X x Y x Z at rotation 0.
    let stated_size = Authority::UserStatedExact;
    let proposed_size = Authority::ProposedDefault;
    let table = s.box_type("Large table", (48, 82, 36), stated_size)?;
    let chest = s.box_type("Tool chest", (20, 42, 56), stated_size)?;
    let rack = s.box_type("Storage rack", (24, 80, 76), stated_size)?;
    let band_saw = s.box_type("Band saw", (30, 26, 68), proposed_size)?;
    let sander = s.box_type("Belt sander", (30, 20, 48), proposed_size)?;
    let grinder = s.box_type("Bench grinder", (20, 14, 44), proposed_size)?;
    let laser = s.box_type("CO2 laser", (56, 36, 42), proposed_size)?;
    let drill = s.box_type("Drill press", (24, 16, 66), proposed_size)?;
    let cabinet = s.box_type("File cabinet", (15, 28, 52), proposed_size)?;
    let p = Source::Proposed;
    for (element_type, center, turns) in [
        (rack, (199, 386), 0),
        (rack, (199, 236), 0),
        (rack, (130, 134), 1),
        (rack, (46, 134), 1),
        (table, (100, 250), 0),
        (chest, (16, 190), 0),
        (laser, (40, 320), 0),
        (band_saw, (130, 330), 0),
        (drill, (170, 330), 0),
        (sander, (60, 180), 0),
        (grinder, (160, 180), 0),
        (cabinet, (199, 160), 0),
    ] {
        s.place(storey, element_type, center, turns, p, 0)?;
    }
    Ok(s.text())
}
