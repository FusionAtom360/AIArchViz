//! Reference resolution tests.

use super::*;

fn blank() -> ReferenceRequest {
    ReferenceRequest {
        label: None,
        kind: None,
        name: None,
        pointed: false,
        selected: false,
        region: None,
        nearest_to: None,
        context: plan(),
        cursor: None,
    }
}

fn of_kind(kind: EntityKind) -> ReferenceRequest {
    ReferenceRequest {
        kind: Some(kind),
        ..blank()
    }
}

fn named(name: &str) -> ReferenceRequest {
    ReferenceRequest {
        name: Some(name.into()),
        ..blank()
    }
}

fn reference(doc: &Document, request: &ReferenceRequest) -> ReferenceResult {
    let result = ok(resolve_reference(doc, request));
    assert!(bytes(&result) <= MAX_RESULT_BYTES);
    result
}

fn ids(result: &ReferenceResult) -> Vec<Uuid> {
    result.candidates.iter().map(|c| c.id).collect()
}

/// One candidate, certain, matched on `basis`.
fn assert_certain(result: &ReferenceResult, want: Uuid, basis: Basis) {
    assert_eq!(ids(result), vec![want], "{result:?}");
    assert_eq!(result.candidates[0].confidence, Confidence::Certain);
    assert_eq!(result.candidates[0].basis, basis);
    assert_eq!(result.ambiguity, None);
}

/// Several candidates, all possible, and a Referent ambiguity with no
/// default.
fn assert_referent(result: &ReferenceResult, want: &[Uuid]) {
    assert_eq!(ids(result), want, "{result:?}");
    assert!(
        result
            .candidates
            .iter()
            .all(|c| c.confidence == Confidence::Possible)
    );
    let a = some(result.ambiguity.as_ref());
    assert_eq!(a.kind, AmbiguityKind::Referent);
    assert_eq!(a.default, None);
}

/// Three rooms with one box each (EQ-001 to EQ-003, 100 in apart).
fn shop() -> Document {
    let mut doc = row(3, 0, 1, "Shop");
    for (n, name) in [(0, "Office"), (1, "Paint Booth"), (2, "Storage")] {
        some(doc.spaces.get_mut(&id(3, n))).name = name.into();
    }
    some(doc.element_types.get_mut(&id(7, 0))).name = "Compressor".into();
    some(doc.materials.get_mut(&id(6, 0))).name = "Drywall".into();
    some(doc.datums.get_mut(&id(8, 0))).name = "North Pin".into();
    doc
}

fn boxes() -> [Uuid; 3] {
    [id(14, 0), id(14, 100), id(14, 200)]
}

#[test]
fn a_label_beats_everything_else() {
    let doc = shop();
    let request = ReferenceRequest {
        label: Some("EQ-002".into()),
        kind: Some(EntityKind::Wall),
        name: Some("Drywall".into()),
        selected: true,
        ..blank()
    };
    assert_certain(&reference(&doc, &request), boxes()[1], Basis::Label);
    // A label no entity has matches nothing; nothing else is tried.
    let request = ReferenceRequest {
        label: Some("EQ-099".into()),
        kind: Some(EntityKind::Occurrence),
        ..blank()
    };
    let got = reference(&doc, &request);
    assert!(got.candidates.is_empty() && got.ambiguity.is_none() && got.total == 0);
}

#[test]
fn several_matches_are_a_referent_ambiguity() {
    let doc = shop();
    let got = reference(&doc, &of_kind(EntityKind::Occurrence));
    assert_referent(&got, &boxes());
    assert!(got.candidates.iter().all(|c| c.basis == Basis::Kind));
    let got = reference(&doc, &of_kind(EntityKind::Material));
    assert_certain(&got, id(6, 0), Basis::Kind);
    let got = reference(&doc, &of_kind(EntityKind::Door));
    assert!(got.candidates.is_empty() && got.ambiguity.is_none());
}

#[test]
fn names_match_ignoring_case_and_an_item_has_its_types_name() {
    let doc = shop();
    let got = reference(&doc, &named("paint booth"));
    assert_certain(&got, id(3, 1), Basis::Name);
    let name = some(got.candidates[0].name.as_ref());
    assert_eq!(name.untrusted, "Paint Booth");
    assert_certain(&reference(&doc, &named("DRYWALL")), id(6, 0), Basis::Name);
    assert_certain(&reference(&doc, &named("north pin")), id(8, 0), Basis::Name);
    // "the compressor": the items of that type, not the type.
    assert_referent(&reference(&doc, &named("compressor")), &boxes());
    // The type itself when asked for by kind.
    let request = ReferenceRequest {
        kind: Some(EntityKind::ElementType),
        ..named("compressor")
    };
    assert_certain(&reference(&doc, &request), id(7, 0), Basis::Name);
    // No synonyms and no partial names.
    for name in ["booth", "air compressor", "sheetrock"] {
        assert!(
            reference(&doc, &named(name)).candidates.is_empty(),
            "{name}"
        );
    }
}

#[test]
fn this_takes_the_hovered_entity_then_the_selection() {
    let doc = shop();
    let [a, b, c] = boxes();
    let this = |kind, hovered, selection: &[Uuid]| {
        let request = ReferenceRequest {
            pointed: true,
            kind,
            context: ViewContext {
                hovered,
                selection: selection.to_vec(),
                ..plan()
            },
            ..blank()
        };
        reference(&doc, &request)
    };
    let item = Some(EntityKind::Occurrence);
    assert_certain(&this(item, Some(a), &[b]), a, Basis::Pointed);
    // The pointer is over a wall: "this box" is the selected one.
    assert_certain(&this(item, Some(id(2, 0)), &[b]), b, Basis::Pointed);
    assert_certain(&this(None, Some(id(2, 0)), &[b]), id(2, 0), Basis::Pointed);
    assert_certain(&this(item, None, &[c]), c, Basis::Pointed);
    assert_referent(&this(item, None, &[c, b]), &[b, c]);
    // Nothing pointed at or selected: nothing, not every box.
    assert!(this(item, None, &[]).candidates.is_empty());
    assert!(this(item, Some(id(99, 0)), &[]).candidates.is_empty());
}

#[test]
fn selected_means_the_selection_only() {
    let doc = shop();
    let [a, b, _] = boxes();
    let request = ReferenceRequest {
        selected: true,
        kind: Some(EntityKind::Occurrence),
        context: ViewContext {
            hovered: Some(a),
            selection: vec![b, id(2, 0)],
            ..plan()
        },
        ..blank()
    };
    assert_certain(&reference(&doc, &request), b, Basis::Selected);
}

#[test]
fn a_region_narrows_the_candidates() {
    let doc = shop();
    let request = ReferenceRequest {
        region: Some(RegionQuery {
            space: Some(id(3, 2)),
            ..RegionQuery::default()
        }),
        ..of_kind(EntityKind::Occurrence)
    };
    assert_certain(&reference(&doc, &request), boxes()[2], Basis::Kind);
}

#[test]
fn nearest_to_orders_and_only_a_strictly_nearest_match_is_certain() {
    let mut doc = shop();
    let [a, b, c] = boxes();
    let near = |doc: &Document, from| {
        let request = ReferenceRequest {
            nearest_to: Some(from),
            ..of_kind(EntityKind::Occurrence)
        };
        reference(doc, &request)
    };
    // From the first box: the second, then the third.
    let got = near(&doc, a);
    assert_eq!(ids(&got), vec![b, c]);
    assert_eq!(got.candidates[0].confidence, Confidence::Certain);
    assert_eq!(got.candidates[1].confidence, Confidence::Possible);
    assert_eq!(got.ambiguity, None);
    // The middle box is exactly between the other two: no tie is broken.
    some(doc.occurrences.get_mut(&c)).center.x = len(10 + 200);
    assert_referent(&near(&doc, b), &[a, c]);
    // An entity with no place in plan is nothing to be near.
    let request = ReferenceRequest {
        nearest_to: Some(id(6, 0)),
        ..of_kind(EntityKind::Occurrence)
    };
    assert_eq!(resolve_reference(&doc, &request), Err(QueryError::NotFound));
}

#[test]
fn a_request_that_describes_nothing_is_refused() {
    let doc = shop();
    for request in [
        blank(),
        ReferenceRequest {
            nearest_to: Some(boxes()[0]),
            ..blank()
        },
        ReferenceRequest {
            pointed: true,
            selected: true,
            ..blank()
        },
    ] {
        assert!(matches!(
            resolve_reference(&doc, &request),
            Err(QueryError::BadRequest(_))
        ));
    }
}

#[test]
fn many_candidates_are_paged_and_stored_names_are_marked() {
    let mut doc = big(&"name \"\u{1}é".repeat(100));
    let template: ElementType = some(doc.element_types.get(&id(7, 0))).clone();
    doc.element_types.insert(
        id(7, 0),
        ElementType {
            name: MARK.into(),
            ..template
        },
    );
    let request = named(MARK);
    let got = pages(
        |cursor| {
            resolve_reference(
                &doc,
                &ReferenceRequest {
                    cursor,
                    ..request.clone()
                },
            )
        },
        |r| r.next,
    );
    assert!(got.len() > 1);
    // Every page says the result is ambiguous.
    assert!(got.iter().all(|r| r.ambiguity.is_some() && r.total == 250));
    let all: BTreeSet<Uuid> = got.iter().flat_map(ids).collect();
    assert_eq!(all, doc.occurrences.keys().copied().collect());
    let seen: usize = got.iter().map(|r| marked(&json(r), "")).sum();
    assert_eq!(seen, 250);
}
