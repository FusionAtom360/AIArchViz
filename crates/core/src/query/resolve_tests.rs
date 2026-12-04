//! get_view_context, resolve_reference and resolve_direction (T-302, Q-100).

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::tests::{MARK, big, bytes, id, json, len, marked, ok, pages, row, some};
use super::*;
use crate::document::{Axis, Document, ElementType, Millidegrees, Point};
use crate::proposal::AmbiguityKind;
use crate::view::{CameraPitch, CameraPose, ViewContext, ViewFrame};

use DirectionTerm as T;

fn plus(axis: Axis) -> AxisSign {
    AxisSign {
        axis,
        sign: Sign::Positive,
    }
}

fn minus(axis: Axis) -> AxisSign {
    AxisSign {
        axis,
        sign: Sign::Negative,
    }
}

const EAST: fn() -> AxisSign = || plus(Axis::X);
const WEST: fn() -> AxisSign = || minus(Axis::X);
const NORTH: fn() -> AxisSign = || plus(Axis::Y);
const SOUTH: fn() -> AxisSign = || minus(Axis::Y);

fn plan() -> ViewContext {
    ViewContext {
        frame: ViewFrame::Plan,
        selection: Vec::new(),
        hovered: None,
    }
}

/// A 3D view facing `heading` millidegrees, tilted `pitch`.
fn camera(heading: u32, pitch: i32) -> ViewContext {
    ViewContext {
        frame: ViewFrame::ThreeD(CameraPose {
            x: len(0),
            y: len(0),
            z: len(64),
            heading: some(Millidegrees::new(heading % Millidegrees::TURN)),
            pitch: some(CameraPitch::new(pitch)),
        }),
        ..plan()
    }
}

fn direction(doc: &Document, request: DirectionRequest) -> DirectionResult {
    let result = ok(resolve_direction(doc, &request));
    assert!(bytes(&result) <= MAX_RESULT_BYTES);
    result
}

fn ask(term: DirectionTerm, context: ViewContext) -> DirectionRequest {
    DirectionRequest {
        term,
        context,
        subject: None,
        target: None,
        wall: None,
    }
}

fn relative(term: DirectionTerm, context: ViewContext) -> DirectionResult {
    direction(&row(1, 0, 0, "Shop"), ask(term, context))
}

fn assert_resolved(result: &DirectionResult, want: AxisSign, frame: DirectionFrame) {
    assert_eq!(result.resolved, Some(want), "{result:?}");
    assert_eq!(result.ambiguity, None);
    assert_eq!(result.frame, Some(frame));
}

/// A Direction ambiguity with exactly `want` as candidates and no default.
fn assert_ambiguous(result: &DirectionResult, want: &[AxisSign]) {
    assert_eq!(result.resolved, None, "{result:?}");
    let a = some(result.ambiguity.as_ref());
    assert_eq!(a.kind, AmbiguityKind::Direction);
    assert_eq!(a.default, None);
    assert_eq!(a.candidates, want);
}

#[test]
fn get_view_context_returns_the_context_it_is_given() {
    for context in [
        ViewContext {
            selection: vec![id(2, 0), id(2, 1)],
            hovered: Some(id(2, 2)),
            ..camera(123_456, -7_000)
        },
        ViewContext {
            selection: vec![id(14, 0)],
            ..plan()
        },
    ] {
        let got = ok(get_view_context(&context, None));
        assert_eq!(got.frame, context.frame);
        assert_eq!(got.selection, context.selection);
        assert_eq!(got.hovered, context.hovered);
        assert_eq!(
            (got.total as usize, got.next),
            (context.selection.len(), None)
        );
        // As JSON: the context's own members, unchanged.
        let out = json(&got);
        for (key, value) in some(json(&context).as_object()) {
            assert_eq!(&out[key], value, "{key}");
        }
    }
}

#[test]
fn a_long_selection_is_paged_within_the_bound() {
    let context = ViewContext {
        selection: (0..500).map(|n| id(14, n)).collect(),
        ..camera(0, 0)
    };
    let got = pages(|c| get_view_context(&context, c), |r| r.next);
    assert!(got.len() > 1);
    let all: Vec<Uuid> = got.iter().flat_map(|r| r.selection.clone()).collect();
    assert_eq!(all, context.selection);
}

#[test]
fn in_the_plan_view_directions_follow_the_screen() {
    for (term, want) in [
        (T::Right, EAST()),
        (T::Left, WEST()),
        (T::Forward, NORTH()),
        (T::Back, SOUTH()),
    ] {
        assert_resolved(&relative(term, plan()), want, DirectionFrame::Plan);
    }
}

/// Mirrored views: facing back toward -Y or -X, the screen's right is a
/// negative world axis (south view) or the axes swap (west, east).
#[test]
fn mirrored_views_turn_left_and_right_around() {
    // heading, then right, left, forward, back.
    for (heading, want) in [
        (90_000, [EAST(), WEST(), NORTH(), SOUTH()]),
        (270_000, [WEST(), EAST(), SOUTH(), NORTH()]),
        (180_000, [NORTH(), SOUTH(), WEST(), EAST()]),
        (0, [SOUTH(), NORTH(), EAST(), WEST()]),
        // Off axis, but within the ratio.
        (250_000, [WEST(), EAST(), SOUTH(), NORTH()]),
        (359_999, [SOUTH(), NORTH(), EAST(), WEST()]),
    ] {
        for (term, want) in [T::Right, T::Left, T::Forward, T::Back].iter().zip(want) {
            let got = relative(*term, camera(heading, -30_000));
            assert_resolved(&got, want, DirectionFrame::Camera);
        }
    }
}

/// tan(34.992 deg) is just under 0.7 and tan(34.993 deg) just over it.
#[test]
fn diagonal_views_are_ambiguous_past_the_ratio() {
    let right = |heading| relative(T::Right, camera(heading, 0));
    assert_resolved(&right(90_000 + 34_992), EAST(), DirectionFrame::Camera);
    assert_resolved(&right(90_000 - 34_992), EAST(), DirectionFrame::Camera);
    // Facing northwest the right is between east and north.
    assert_ambiguous(&right(90_000 + 34_993), &[EAST(), NORTH()]);
    assert_ambiguous(&right(135_000), &[EAST(), NORTH()]);
    // Facing northeast it is between south and east.
    assert_ambiguous(&right(90_000 - 34_993), &[SOUTH(), EAST()]);
    assert_ambiguous(&right(45_000), &[SOUTH(), EAST()]);
    // The other terms follow the same view.
    let at = camera(135_000, 45_000);
    assert_ambiguous(&relative(T::Left, at.clone()), &[WEST(), SOUTH()]);
    assert_ambiguous(&relative(T::Forward, at.clone()), &[NORTH(), WEST()]);
    assert_ambiguous(&relative(T::Back, at), &[SOUTH(), EAST()]);
}

proptest! {
    /// Over every heading and pitch: ambiguous exactly when the camera is
    /// more than 34.992 degrees off every axis; otherwise right is the axis
    /// nearest the camera's own right.
    #[test]
    fn every_heading_resolves_to_the_nearest_axis_or_is_ambiguous(
        heading in 0u32..360_000,
        pitch in -90_000i32..=90_000,
    ) {
        let got = relative(T::Right, camera(heading, pitch));
        let right = (heading + 270_000) % 360_000;
        let nearest = (right + 45_000) / 90_000 % 4;
        let off = i64::from((right + 45_000) % 90_000) - 45_000;
        let axes = [EAST(), NORTH(), WEST(), SOUTH()];
        if off.abs() > 34_992 {
            let a = some(got.ambiguity);
            prop_assert_eq!(a.candidates.len(), 2);
            prop_assert!(a.candidates.contains(&axes[nearest as usize]));
        } else {
            prop_assert_eq!(got.resolved, Some(axes[nearest as usize]));
        }
    }
}

#[test]
fn compass_terms_ignore_the_view() {
    for (term, want) in [
        (T::North, NORTH()),
        (T::South, SOUTH()),
        (T::East, EAST()),
        (T::West, WEST()),
    ] {
        for context in [plan(), camera(135_000, 0), camera(270_000, 0)] {
            assert_resolved(&relative(term, context), want, DirectionFrame::Compass);
        }
    }
}

/// One room with two 6 in square items: EQ-001 centered at (20, 20) in and
/// EQ-002 at (x, y) in nanometers.
fn two_items(x: Length, y: Length) -> (Document, Uuid, Uuid) {
    let mut doc = row(1, 0, 2, "Shop");
    let (a, b) = (id(14, 0), id(14, 1));
    some(doc.occurrences.get_mut(&a)).center = Point {
        x: len(20),
        y: len(20),
    };
    some(doc.occurrences.get_mut(&b)).center = Point { x, y };
    (doc, a, b)
}

fn toward(x: Length, y: Length) -> DirectionResult {
    let (doc, a, b) = two_items(x, y);
    let request = DirectionRequest {
        subject: Some(a),
        target: Some(b),
        // A mirrored view changes nothing.
        ..ask(T::Toward, camera(270_000, 0))
    };
    direction(&doc, request)
}

#[test]
fn toward_resolves_relative_to_the_named_entity() {
    let nm = |n| Length::from_nanometers(len(1).nanometers() * 33 + n);
    let frame = DirectionFrame::Target;
    // One gap: the footprints overlap on the other axis.
    assert_resolved(&toward(len(60), len(22)), EAST(), frame);
    assert_resolved(&toward(len(8), len(20)), WEST(), frame);
    assert_resolved(&toward(len(22), len(60)), NORTH(), frame);
    assert_resolved(&toward(len(20), len(5)), SOUTH(), frame);
    // Gaps of 10 in and 7 in: the ratio is 0.7 and does not exceed it.
    assert_resolved(&toward(len(36), nm(0)), EAST(), frame);
    // A nanometer more does.
    assert_ambiguous(&toward(len(36), nm(1)), &[EAST(), NORTH()]);
    assert_resolved(&toward(nm(0), len(36)), NORTH(), frame);
    assert_ambiguous(&toward(len(4), len(4)), &[WEST(), SOUTH()]);
    // Overlapping or touching on both axes: any of the four.
    let all = [EAST(), WEST(), NORTH(), SOUTH()];
    assert_ambiguous(&toward(len(22), len(22)), &all);
    assert_ambiguous(&toward(len(26), len(26)), &all);
}

#[test]
fn toward_a_wall_goes_along_its_normal() {
    let (doc, a, _) = two_items(len(60), len(20));
    // W-001 is the south wall, the last one the east cross wall.
    for (wall, want) in [(id(2, 0), SOUTH()), (id(2, 201), EAST())] {
        let request = DirectionRequest {
            subject: Some(a),
            target: Some(wall),
            ..ask(T::Toward, plan())
        };
        assert_resolved(&direction(&doc, request), want, DirectionFrame::Target);
    }
}

#[test]
fn along_the_wall_without_a_target_has_two_senses() {
    let doc = row(1, 0, 1, "Shop");
    for (wall, want) in [
        (id(2, 0), [EAST(), WEST()]),
        (id(2, 200), [NORTH(), SOUTH()]),
    ] {
        let request = DirectionRequest {
            wall: Some(wall),
            subject: Some(id(14, 0)),
            ..ask(T::AlongWall, camera(90_000, 0))
        };
        let got = direction(&doc, request);
        assert_ambiguous(&got, &want);
        assert_eq!(got.frame, None);
    }
}

#[test]
fn along_the_wall_with_a_target_goes_toward_it() {
    let ask_along = |x, y, wall| {
        let (doc, a, b) = two_items(x, y);
        let request = DirectionRequest {
            wall: Some(wall),
            subject: Some(a),
            target: Some(b),
            ..ask(T::AlongWall, plan())
        };
        direction(&doc, request)
    };
    let (south, west) = (id(2, 0), id(2, 200));
    let frame = DirectionFrame::Target;
    // The target is northeast: each wall takes its own component.
    assert_resolved(&ask_along(len(60), len(60), south), EAST(), frame);
    assert_resolved(&ask_along(len(60), len(60), west), NORTH(), frame);
    assert_resolved(&ask_along(len(8), len(60), south), WEST(), frame);
    // Abreast of the subject: neither way along that wall is toward it.
    assert_ambiguous(&ask_along(len(20), len(60), south), &[EAST(), WEST()]);
}

#[test]
fn direction_requests_missing_what_they_need_are_refused() {
    let doc = row(1, 0, 2, "Shop");
    let (a, b, wall) = (id(14, 0), id(14, 1), id(2, 0));
    let refused = |term, subject, target, wall| {
        let request = DirectionRequest {
            subject,
            target,
            wall,
            ..ask(term, plan())
        };
        match resolve_direction(&doc, &request) {
            Err(e) => e,
            Ok(r) => panic!("{term:?} resolved: {r:?}"),
        }
    };
    let bad = |e| matches!(e, QueryError::BadRequest(_));
    assert!(bad(refused(T::Toward, None, Some(b), None)));
    assert!(bad(refused(T::Toward, Some(a), None, None)));
    assert!(bad(refused(T::AlongWall, Some(a), Some(b), None)));
    assert!(bad(refused(T::AlongWall, None, Some(b), Some(wall))));
    // Not a wall, no such entity, and an entity with no place in plan.
    let missing = QueryError::NotFound;
    assert_eq!(refused(T::AlongWall, None, None, Some(a)), missing);
    assert_eq!(refused(T::Toward, Some(a), Some(id(99, 0)), None), missing);
    assert_eq!(refused(T::Toward, Some(a), Some(id(7, 0)), None), missing);
}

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
