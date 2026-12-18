//! Find, filter and region index tests.

use super::*;

#[test]
fn the_region_index_counts_what_each_space_holds() {
    let mut doc = row(2, 1, 2, "Room");
    // One item moved outside both rooms.
    some(doc.occurrences.get_mut(&id(14, 1))).center.y = len(500);
    let summary = ok(get_scene_summary(&doc, None));
    assert_eq!(summary.counts["wall"], 7);
    assert_eq!(summary.counts["window"], 2);
    assert_eq!(summary.counts["occurrence"], 4);
    assert_eq!(summary.regions.len(), 3);
    let west = &summary.regions[0];
    assert_eq!(west.region.space, Some(id(3, 0)));
    let counts: Vec<(&str, u32)> = west.counts.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(
        counts,
        vec![
            ("ceiling", 1),
            ("occurrence", 1),
            ("slab", 1),
            ("wall", 4),
            ("window", 1)
        ]
    );
    // The shared cross wall counts in both rooms.
    assert_eq!(summary.regions[1].counts["wall"], 4);
    let outside = &summary.regions[2];
    assert!(outside.region.outside);
    assert_eq!(outside.counts["occurrence"], 1);
    assert_eq!(outside.counts.get("wall"), None);
}

#[test]
fn find_filters_by_region_type_and_label() {
    let mut doc = row(2, 1, 2, "Room");
    some(doc.occurrences.get_mut(&id(14, 1))).center.y = len(500);
    let storey = doc.storeys.keys().next().copied();
    let inside = |n: u16| {
        Some(RegionQuery {
            space: Some(id(3, n)),
            ..RegionQuery::default()
        })
    };
    let outside = Some(RegionQuery {
        storey,
        outside: true,
        ..RegionQuery::default()
    });
    let found = |kind, region| -> Vec<Uuid> {
        let request = FindRequest {
            kind: Some(kind),
            region,
            ..FindRequest::default()
        };
        find_all(&doc, &request).iter().map(|i| i.id).collect()
    };
    assert_eq!(found(EntityKind::Occurrence, inside(0)), vec![id(14, 0)]);
    assert_eq!(
        found(EntityKind::Occurrence, outside.clone()),
        vec![id(14, 1)]
    );
    assert_eq!(found(EntityKind::Window, inside(1)), vec![id(10, 100)]);
    assert_eq!(found(EntityKind::Wall, inside(1)).len(), 4);
    assert_eq!(found(EntityKind::Door, inside(1)), Vec::<Uuid>::new());
    let labeled = FindRequest {
        label: Some("W-002".into()),
        ..FindRequest::default()
    };
    let ids: Vec<Uuid> = find_all(&doc, &labeled).iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![id(2, 100)]);
    for bad in [
        RegionQuery::default(),
        RegionQuery {
            space: Some(id(3, 0)),
            outside: true,
            ..RegionQuery::default()
        },
    ] {
        let request = FindRequest {
            region: Some(bad),
            ..FindRequest::default()
        };
        let r = find_entities(&doc, &request);
        assert!(matches!(r, Err(QueryError::BadRequest(_))), "{r:?}");
    }
    assert!(serde_json::from_str::<FindRequest>("{\"nearest\":1}").is_err());
}

/// T-385: part of a stored name, ignoring case.
#[test]
fn find_filters_by_part_of_a_name() {
    let doc = row(2, 1, 2, "Paint Booth");
    let found = |name: &str, kind| {
        ok(find_entities(
            &doc,
            &FindRequest {
                name: Some(name.to_string()),
                kind,
                ..FindRequest::default()
            },
        ))
    };
    let spaces = found("nt bo", Some(EntityKind::Space));
    assert_eq!(spaces.total, 2);
    assert_eq!(found("PAINT", Some(EntityKind::Space)).items, spaces.items);
    // An item is found by its type's name, and so is the type itself.
    let items = found("paint", Some(EntityKind::Occurrence));
    assert_eq!(items.total, 4);
    assert_eq!(found("paint", Some(EntityKind::ElementType)).total, 1);
    let all = found("paint", None);
    assert!(all.items.iter().any(|i| i.kind == EntityKind::Occurrence));
    // A wall has no name.
    assert_eq!(found("paint", Some(EntityKind::Wall)).total, 0);
    assert_eq!(found("no such thing", None).total, 0);
    // The whole count, whatever fits on the page.
    let many = ok(find_entities(
        &big("Rolling Cabinet"),
        &FindRequest {
            name: Some("cabinet".to_string()),
            kind: Some(EntityKind::Occurrence),
            ..FindRequest::default()
        },
    ));
    assert_eq!(many.total, 250);
    assert!(many.items.len() < 250);
}

#[test]
fn nearest_to_selection_orders_by_the_gap_between_footprints() {
    // Items 6 in square centered at x = 10, 19, 28, 37 in.
    let doc = row(1, 0, 4, "Room");
    let request = |selection: Vec<Uuid>| FindRequest {
        kind: Some(EntityKind::Occurrence),
        nearest_to_selection: Some(selection),
        ..FindRequest::default()
    };
    let got = find_all(&doc, &request(vec![id(14, 3)]));
    let ids: Vec<Uuid> = got.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![id(14, 2), id(14, 1), id(14, 0)]);
    assert_eq!(
        field(&got[0].dimensions, "gap_x"),
        Some(&Value::from("0'-3\""))
    );
    // Nearest to any of the selected.
    let got = find_all(&doc, &request(vec![id(14, 0), id(14, 3)]));
    assert_eq!(got.len(), 2);
    let empty = find_entities(&doc, &request(Vec::new()));
    assert!(matches!(empty, Err(QueryError::BadRequest(_))));
    // Walls and openings have footprints too: the window spans 8 to 20 in.
    let doc = row(1, 1, 1, "Room");
    let got = find_all(
        &doc,
        &FindRequest {
            nearest_to_selection: Some(vec![id(10, 0)]),
            ..FindRequest::default()
        },
    );
    let wall = some(got.iter().find(|i| i.id == id(2, 200)));
    assert_eq!(
        field(&wall.dimensions, "gap_x"),
        Some(&Value::from("0'-6\""))
    );
}

#[test]
fn measure_matches_references_and_footprint_gaps() {
    let doc = row(1, 0, 2, "Room");
    let center = |n| Reference::WallCenter { wall: id(2, n) };
    let refs = |a, b| {
        let request = MeasureRequest::References {
            a: center(a),
            b: center(b),
            axis: Axis::X,
        };
        ok(measure(&doc, &request))
    };
    let distance = |d: &str| MeasureResult::References { distance: d.into() };
    assert_eq!(refs(200, 201), distance("8'-4\""));
    assert_eq!(refs(201, 200), distance("-8'-4\""));
    let gaps = |a, b| measure(&doc, &MeasureRequest::Footprints { a, b });
    let expect = |x: &str, y: &str| {
        Ok(MeasureResult::Footprints {
            gap_x: x.into(),
            gap_y: y.into(),
        })
    };
    // Items 6 in square, 9 in apart on centers.
    assert_eq!(gaps(id(14, 0), id(14, 1)), expect("0'-3\"", "0'-0\""));
    // The south wall's face is 2 in north of its reference line; the item's
    // near edge is 12 in.
    assert_eq!(gaps(id(14, 0), id(2, 0)), expect("0'-0\"", "0'-10\""));
    assert_eq!(gaps(id(3, 0), id(2, 0)), Err(QueryError::NotFound));
}

#[test]
fn list_violations_lists_validity_violations_and_conflicts() {
    let mut doc = row(1, 0, 2, "Room");
    let clean = ok(list_violations(&doc, None));
    assert_eq!((clean.total, clean.blocks_commit), (0, false));
    // The two items are 3 in apart; require 5, and say the cross walls are
    // 100 in and 90 in apart at once.
    let constraint = |kind| Constraint {
        kind,
        status: ConstraintStatus::Driving,
        source: Source::UserStated,
        provenance: None,
    };
    doc.constraints.insert(
        id(17, 0),
        constraint(ConstraintKind::MinClearance {
            object: id(14, 0),
            other: id(14, 1),
            value: len(5),
        }),
    );
    for (n, value) in [(1, 100), (2, 90)] {
        doc.constraints.insert(
            id(17, n),
            constraint(ConstraintKind::Distance {
                a: Reference::WallCenter { wall: id(2, 200) },
                b: Reference::WallCenter { wall: id(2, 201) },
                axis: Axis::X,
                value: len(value),
                tolerance: None,
            }),
        );
    }
    let got = ok(list_violations(&doc, None));
    assert!(got.blocks_commit);
    let text = ok(to_canonical_json(&got));
    for part in [
        r#""kind":"min_clearance""#,
        r#""required":"0'-5\"""#,
        r#""gap_x":"0'-3\"""#,
        r#""type":"conflict""#,
        r#""residual":"#,
        r#""acknowledged":false"#,
    ] {
        assert!(text.contains(part), "{part} not in {text}");
    }
}

#[test]
fn required_parameters_are_cores_in_order_with_shown_defaults() {
    let doc = row(2, 0, 0, "Room");
    let core = ok(crate::params::required_parameters(&doc));
    let got: Vec<ParameterItem> = pages(|c| required_parameters(&doc, c), |r| r.next)
        .into_iter()
        .flat_map(|r| r.items)
        // The under-dimensioned classes follow the core list (T-325).
        .filter(|p| p.reason != crate::params::Reason::Underconstrained)
        .collect();
    assert_eq!(got.len(), core.len());
    for (a, b) in got.iter().zip(&core) {
        assert_eq!((a.entity.id, &a.field), (b.entity, &b.field));
        assert_eq!(a.proposed, b.proposed_display);
    }
    assert!(ok(required_parameters(&doc, None)).provisional);
    let slab = got.iter().find(|p| p.collection == "slabs");
    assert_eq!(slab.and_then(|p| p.proposed.as_deref()), Some("0'-4\""));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn any_stored_text_stays_bounded_and_marked(tail in "\\PC{0,300}", control in 0u8..32) {
        let text = format!("{MARK}{}{tail}", char::from(control).to_string().repeat(300));
        let doc = row(2, 1, 1, &text);
        // `everything` asserts the bound on every page.
        let seen: usize = everything(&doc).iter().map(|v| marked(v, "")).sum();
        prop_assert!(seen > 0);
    }
}
