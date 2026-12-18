use super::*;

/// Done when: a user can build a rectangular room from four typed
/// dimensions and a wall thickness, and a conflict names both
/// constraints. Each step is what the app does on that input.
#[test]
fn a_rectangular_room_from_four_typed_dimensions_and_a_wall_thickness() {
    let (dir, _) = empty_project("dimension-room");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));

    // The storey and origin datum, then four drawn walls at placeholder
    // positions (T-202b), each confirmed.
    let setup = commands(&session, setup_actions(&session.document()));
    let pending = session
        .propose_commands(setup)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(confirm(&session, &pending), 1);
    let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 10 * FT), (0, 10 * FT)],
        nodes: Vec::new(),
        closed: true,
    };
    let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(confirm(&session, &pending), 2);

    // Nothing dimensions the walls yet: all four are underconstrained.
    let doc = session.document();
    let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
    let all: BTreeSet<_> = doc.walls.keys().copied().collect();
    assert_eq!(underconstrained_walls(&doc, &solved), all);

    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let south = wall(&scene, Direction::PosX);
    let east = wall(&scene, Direction::PosY);
    let north = wall(&scene, Direction::NegX);
    let west = wall(&scene, Direction::NegY);
    // Four typed dimensions: the datum to the west and south outer
    // faces, then the width and the depth between outer faces. Each
    // pick is read off the plan as it is after the previous commit;
    // None is the origin datum.
    let typed = [
        (None, Direction::NegY, "0\"", "0'-0\""),
        (None, Direction::PosX, "0 in", "0'-0\""),
        (
            Some(Direction::NegY),
            Direction::PosY,
            "14' 6 1/2\"",
            "14'-6 1/2\"",
        ),
        (Some(Direction::PosX), Direction::NegX, "135in", "11'-3\""),
    ];
    let mut version = 2;
    for (from, to, text, echo) in typed {
        let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
        let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
        let b = on_right_face(&wall(&now, to));
        let pending = dimension(&session, a, b, text, echo);
        let line = pending.echo().join(" ");
        assert!(line.contains(echo), "proposal echo {line:?} shows {echo}");
        assert_eq!(session.version(), version, "nothing commits unconfirmed");
        version += 1;
        assert_eq!(confirm(&session, &pending), version);
    }
    let doc = session.document();
    let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(underconstrained_walls(&doc, &solved), BTreeSet::new());

    // The interview panel groups the four catalog walls; a typed 6"
    // total sets the stud to 5" for every wall in the group.
    let groups = wall_groups(&doc);
    assert_eq!(groups.len(), 1, "{groups:?}");
    let group = &groups[0];
    assert_eq!(group.walls.len(), 4);
    assert_eq!(
        total(&group.layers).map(format_length),
        Ok("0'-4 1/2\"".to_string())
    );
    let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
    let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
    let actions = set_layers(group, &layers).unwrap_or_else(|e| panic!("{e}"));
    let pending = session
        .propose_commands(commands(&session, actions))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.echo().len(), 4, "{:?}", pending.echo());
    version += 1;
    assert_eq!(confirm(&session, &pending), version);

    // The room: outer faces where the dimensions put them, 6" walls,
    // nothing free and nothing in conflict.
    let doc = session.document();
    let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(underconstrained_walls(&doc, &solved), BTreeSet::new());
    assert_eq!(solved["conflicts"], serde_json::json!([]));
    assert_eq!(face(&doc, &west), "0'-0\"");
    assert_eq!(face(&doc, &south), "0'-0\"");
    assert_eq!(face(&doc, &east), "14'-6 1/2\"");
    assert_eq!(face(&doc, &north), "11'-3\"");
    for w in doc.walls.values() {
        let set = doc
            .layer_sets
            .get(&w.layer_set)
            .unwrap_or_else(|| panic!("layer set"));
        let sum: i64 = set
            .layers
            .iter()
            .map(|l| l.thickness.value.nanometers())
            .sum();
        assert_eq!(sum, 6 * IN);
        let core = set
            .layers
            .iter()
            .find(|l| l.core)
            .unwrap_or_else(|| panic!());
        assert_eq!(core.thickness.value, Length::from_nanometers(5 * IN));
        assert_eq!(core.thickness.source, Source::UserStated);
        // The reference line stays on the core center.
        assert_eq!(w.left_extent.value, Length::from_nanometers(3 * IN));
        assert_eq!(w.left_extent.source, Source::Derived);
    }
    let mut corners: Vec<(String, String)> = doc
        .nodes
        .values()
        .map(|n| (format_length(n.x), format_length(n.y)))
        .collect();
    corners.sort();
    assert_eq!(
        corners,
        [
            ("0'-3\"".to_string(), "0'-3\"".to_string()),
            ("0'-3\"".to_string(), "11'-0\"".to_string()),
            ("14'-3 1/2\"".to_string(), "0'-3\"".to_string()),
            ("14'-3 1/2\"".to_string(), "11'-0\"".to_string()),
        ]
    );
    // The interview no longer asks for the core or the left extent.
    let rows = session
        .required_parameters()
        .unwrap_or_else(|e| panic!("{e}"));
    for row in rows["parameters"].as_array().into_iter().flatten() {
        let field = row["field"].as_str().unwrap_or_default();
        assert_ne!(field, "/left_extent", "{row}");
        assert_ne!(field, "/layers/1/thickness", "{row}");
    }

    // A fifth dimension that disagrees: a conflict naming both, which
    // cannot be committed.
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let west = wall(&scene, Direction::NegY);
    let east = wall(&scene, Direction::PosY);
    let pending = dimension(
        &session,
        on_right_face(&west),
        on_right_face(&east),
        "15'",
        "15'-0\"",
    );
    let report = conflicts(&doc, &pending);
    let named = format!(
        "the distance from {} right face to {} right face along X",
        west.label, east.label
    );
    assert_eq!(
        report.lines,
        [format!(
            "{named} (15'-0\") conflicts with {named} (14'-6 1/2\")"
        )]
    );
    assert_eq!(report.walls, BTreeSet::from([west.id, east.id]));
    assert!(
        session
            .commit(&confirmed(&session, pending.clone()))
            .is_err(),
        "a conflict blocks commit"
    );
    assert_eq!(session.version(), version);
}
