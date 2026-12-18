//! Bounds, markers, entities and fields.

use super::*;

#[test]
fn a_500_element_fixture_stays_within_the_bound() {
    let doc = big(&"long name \"\u{1}é".repeat(500));
    let elements = doc.walls.len()
        + doc.spaces.len()
        + doc.slabs.len()
        + doc.ceilings.len()
        + doc.openings.len()
        + doc.occurrences.len();
    assert!(elements >= 500, "{elements}");
    // `pages` asserts the bound on every page of every tool.
    let all = everything(&doc);
    assert!(all.len() > 500);
}

#[test]
fn find_pages_hold_every_entity_exactly_once() {
    let doc = big("Shop");
    let request = FindRequest {
        kind: Some(EntityKind::Occurrence),
        ..FindRequest::default()
    };
    let first = ok(find_entities(&doc, &request));
    assert_eq!(first.total, 250);
    assert!(first.next.is_some() && first.items.len() < 250);
    let items = find_all(&doc, &request);
    let ids: BTreeSet<Uuid> = items.iter().map(|i| i.id).collect();
    assert_eq!(items.len(), 250);
    assert_eq!(ids, doc.occurrences.keys().copied().collect());
    // A cursor past the end is an empty last page.
    let past = ok(find_entities(
        &doc,
        &FindRequest {
            cursor: Some(10_000),
            ..request
        },
    ));
    assert!(past.items.is_empty() && past.next.is_none());
}

#[test]
fn a_large_entity_pages_its_fields() {
    let mut doc = big("Shop");
    some(doc.materials.get_mut(&id(6, 0))).properties = (0..400)
        .map(|n| (format!("p{n:03}"), PropertyValue::Integer(n)))
        .collect();
    let got = entity_pages(&doc, id(6, 0));
    assert!(got.len() > 1);
    let fields: Vec<&Field> = got.iter().flat_map(|r| &r.fields).collect();
    assert_eq!(fields.len(), got[0].total as usize);
    assert_eq!(fields.iter().filter(|f| f.name == "property").count(), 400);
}

#[test]
fn the_summary_pages_its_region_index() {
    let doc = row(99, 0, 0, "Room");
    let got = pages(|c| get_scene_summary(&doc, c), |r| r.next);
    assert!(got.len() > 1);
    let regions: usize = got.iter().map(|r| r.regions.len()).sum();
    assert_eq!(regions, 100, "99 spaces and one outside entry");
    assert_eq!(got[0].total_regions, 100);
}

#[test]
fn every_stored_string_carries_the_untrusted_marker() {
    let mut doc = row(2, 1, 1, MARK);
    let storey = *some(doc.storeys.keys().next());
    doc.underlays.insert(
        id(13, 0),
        Underlay {
            name: MARK.into(),
            storey,
            image: id(11, 0),
            calibration: KnownDistance {
                pixel_a: PixelPoint { x: 0, y: 0 },
                pixel_b: PixelPoint { x: 100, y: 0 },
                distance: user(120),
            },
            origin: Point {
                x: len(0),
                y: len(0),
            },
            heading: some(Millidegrees::new(0)),
            check: None,
        },
    );
    doc.features.insert(
        id(15, 0),
        Feature {
            operator: MARK.into(),
            version: 1,
            parameters: [(MARK.to_string(), PropertyValue::String(MARK.into()))].into(),
            targets: vec![id(2, 0)],
            children: Vec::new(),
            proposed: Vec::new(),
        },
    );
    doc.roofs.insert(
        id(16, 0),
        Roof {
            storey,
            footprint: Boundary::FromSpace { space: id(3, 0) },
            slope_direction: Sourced {
                value: Direction::PosX,
                source: Source::UserStated,
            },
            high_edge_height: user(120),
            low_edge_height: None,
            pitch: None,
            ledger: None,
            overhang: Overhang {
                pos_x: proposed(12),
                neg_x: proposed(12),
                pos_y: proposed(12),
                neg_y: proposed(12),
            },
            thickness: proposed(6),
            fascia_depth: proposed(6),
            material_slots: [(MARK.to_string(), id(6, 0))].into(),
        },
    );
    let seen: usize = everything(&doc).iter().map(|v| marked(v, "")).sum();
    assert!(seen >= 25, "{seen}");
    // Every stored free-text string is reachable through get_entity.
    let reads = |entity: Uuid| -> usize {
        entity_pages(&doc, entity)
            .iter()
            .map(|r| marked(&json(r), ""))
            .sum()
    };
    for (entity, strings) in [
        (doc.project.id, 1),
        (doc.building.id, 1),
        (storey, 1),
        (id(8, 0), 1), // datum name
        (*some(doc.layer_sets.keys().next()), 1),
        (id(3, 0), 1),  // space name
        (id(6, 0), 3),  // name, property name and value
        (id(7, 0), 5),  // name, source, license, property
        (id(11, 0), 3), // url, license, log line
        (id(12, 0), 1), // bookmark name
        (id(13, 0), 1), // underlay name
        (id(15, 0), 3), // operator, parameter
        (id(16, 0), 1), // slot name
    ] {
        assert_eq!(reads(entity), strings, "{entity}");
    }
}

#[test]
fn long_strings_are_cut_and_say_so() {
    let t = Untrusted::new(&"x".repeat(1000));
    assert_eq!(t.untrusted.len(), MAX_TEXT_BYTES);
    assert!(t.truncated);
    let t = Untrusted::new(&"\u{1}".repeat(1000));
    assert!(bytes(&t) < MAX_TEXT_BYTES + 60);
    assert_eq!(
        ok(to_canonical_json(&Untrusted::new("Shop"))),
        "{\"untrusted\":\"Shop\"}"
    );
}

#[test]
fn results_carry_dimensions_not_coordinates() {
    let doc = row(2, 1, 1, "Shop");
    for result in everything(&doc) {
        let text = result.to_string();
        // The bookmark stands at x = 12345 in.
        assert!(!text.contains("1028'-9"), "{text}");
        for key in ["\"x\":", "\"y\":", "center", "seed", "position", "origin"] {
            assert!(!text.contains(key), "{key} in {text}");
        }
    }
    let wall = &entity_pages(&doc, id(2, 0))[0];
    assert_eq!(wall.label.as_deref(), Some("W-001"));
    let value = |name| field(&wall.fields, name).cloned();
    assert_eq!(value("length"), Some(Value::from("8'-4\"")));
    assert_eq!(value("thickness"), Some(Value::from("0'-4\"")));
    assert_eq!(value("height"), Some(Value::from("10'-0\"")));
}

#[test]
fn get_entity_takes_an_id_or_a_label() {
    let doc = row(1, 0, 1, "Shop");
    let ask = |id: Option<Uuid>, label: Option<&str>| {
        let request = EntityRequest {
            id,
            label: label.map(String::from),
            cursor: None,
        };
        get_entity(&doc, &request)
    };
    let by_label = ok(ask(None, Some("EQ-001")));
    assert_eq!(by_label.id, id(14, 0));
    assert_eq!(by_label.kind, EntityKind::Occurrence);
    assert!(matches!(ask(None, None), Err(QueryError::BadRequest(_))));
    assert!(matches!(
        ask(Some(id(14, 0)), Some("EQ-001")),
        Err(QueryError::BadRequest(_))
    ));
    assert_eq!(ask(None, Some("EQ-999")), Err(QueryError::NotFound));
    assert_eq!(ask(Some(id(99, 0)), None), Err(QueryError::NotFound));
    let project = ok(ask(Some(doc.project.id), None));
    assert_eq!(project.kind, EntityKind::Project);
}

/// T-331: the agent finds the south wall by its nodes, so a node says where
/// it is, in the lengths a user reads.
#[test]
fn a_node_states_its_position() {
    let doc = row(1, 0, 1, "Shop");
    let (node_id, node) = doc
        .nodes
        .iter()
        .next()
        .map(|(i, n)| (*i, n.clone()))
        .unwrap_or_else(|| panic!("no node"));
    let result = ok(get_entity(
        &doc,
        &EntityRequest {
            id: Some(node_id),
            label: None,
            cursor: None,
        },
    ));
    let value = |name: &str| {
        result
            .fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.clone())
    };
    assert_eq!(
        value("x"),
        Some(Value::from(crate::units::format_length(node.x)))
    );
    assert_eq!(
        value("y"),
        Some(Value::from(crate::units::format_length(node.y)))
    );
}
