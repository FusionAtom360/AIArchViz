//! Door clearance violations (T-551, DEC-62).

use super::*;
use crate::clearance::{ClearanceError, ClearanceRequest, clearance_resolve};
use crate::command::tests::cmd;
use crate::command::{Action, Motion, MoveOccurrence};
use crate::defaults::MIN_JAMB_DISTANCE;
use crate::document::{
    Axis, Boundary, Ceiling, ElementType, Function, Node, Placement, ViolationKey, ViolationKind,
};
use crate::items::tests::{BOX, floor, put};
use crate::log::History;
use crate::proposal::{ProposedAction, commit, derive, propose};
use crate::query::{ViolationItem, list_violations};
use crate::validity::{Violation, blocks_commit, validate};

/// The door kinds of `doc`, each with its sorted entities.
fn found(doc: &Document) -> Vec<(ViolationKind, Vec<Uuid>)> {
    validate(doc, MIN_JAMB_DISTANCE)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|v| !v.key.kind.blocks_commit())
        .map(|v| (v.key.kind, v.key.entities))
        .collect()
}

fn key(kind: ViolationKind, mut ids: Vec<Uuid>) -> (ViolationKind, Vec<Uuid>) {
    ids.sort();
    (kind, ids)
}

fn clearance(a: Uuid, b: Uuid) -> (ViolationKind, Vec<Uuid>) {
    key(ViolationKind::DoorClearance, vec![a, b])
}

/// The 48 x 24 x 30 in box on the floor, its min corner at (x, y) nm.
fn bench(doc: &mut Document, n: u8, x: i64, y: i64) -> Uuid {
    let id = put(doc, n, floor(0, 0, 0), (0, 0));
    set_center(doc, id, x + 24 * IN, y + 12 * IN);
    id
}

fn set_center(doc: &mut Document, id: Uuid, x: i64, y: i64) {
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.center = Point {
            x: len(x),
            y: len(y),
        };
    }
}

/// A hinged door at x = 60 to 96 in: pivot (60, 2), swept to (60, 38).
fn swing_door() -> (Document, Uuid) {
    let mut doc = base();
    let d = door(&mut doc, 1, 60, hinged(HostEnd::NodeA, WallSide::Left, 90));
    (doc, d)
}

#[test]
fn a_swing_reports_a_footprint_it_meets_but_not_one_it_touches() {
    // Each case: the bench's min corner touching the sector, and a
    // nanometer step into it. Along the open leaf, at its tip, and on the
    // arc at (0.6, 0.8) of the radius.
    let on_arc = (60 * IN + 548_640_000, 2 * IN + 731_520_000);
    let cases = [
        ((12 * IN, 8 * IN), (1, 0)),
        ((36 * IN, 38 * IN), (0, -1)),
        (on_arc, (-1, -1)),
        ((96 * IN, 2 * IN), (-1, 0)),
    ];
    for ((x, y), (dx, dy)) in cases {
        let (mut doc, d) = swing_door();
        let b = bench(&mut doc, 1, x, y);
        assert_eq!(found(&doc), vec![], "touching at {x}, {y}");
        set_center(&mut doc, b, x + 24 * IN + dx, y + 12 * IN + dy);
        assert_eq!(found(&doc), vec![clearance(d, b)], "inside at {x}, {y}");
    }
}

#[test]
fn a_swing_ignores_what_it_cannot_hit() {
    let (mut doc, _) = swing_door();
    // Behind the wall, on the other side.
    bench(&mut doc, 1, 60 * IN, -26 * IN);
    // Marked as intentionally overlapping.
    let b = bench(&mut doc, 2, 60 * IN, 10 * IN);
    if let Some(o) = doc.occurrences.get_mut(&b) {
        o.overlap_allowed = true;
    }
    // Above the head (bottom 90 in above the floor).
    let c = bench(&mut doc, 3, 60 * IN, 10 * IN);
    if let Some(o) = doc.occurrences.get_mut(&c) {
        o.overlap_allowed = false;
        o.placement = Placement::CeilingMounted {
            x: sourced(84 * IN),
            y: sourced(22 * IN),
            rotation: Default::default(),
        };
    }
    small_box(&mut doc, c);
    assert_eq!(found(&doc), vec![]);
}

/// Makes `id` a 48 x 24 x 6 in box: hung from the ceiling its bottom is
/// 102 in above the floor.
fn small_box(doc: &mut Document, id: Uuid) {
    let thin = uid(13, 1);
    let Some(t) = doc.element_types.get(&BOX) else {
        return;
    };
    let mut t: ElementType = t.clone();
    t.declared_dimensions.height = len(6 * IN);
    doc.element_types.insert(thin, t);
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.element_type = thin;
    }
}

/// Adds a 4 in wall `n` running +Y at x = `x` in, from y = `from` to 100 in.
fn crosswall(doc: &mut Document, n: u8, x: i64, from: i64) -> Uuid {
    let (a, b, id) = (uid(1, 10 * n), uid(1, 10 * n + 1), uid(2, n));
    for (node, y) in [(a, from), (b, 100)] {
        doc.nodes.insert(
            node,
            Node {
                x: len(x * IN),
                y: len(y * IN),
                join: crate::document::JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
    }
    if let Some(w) = doc.walls.get(&WALL) {
        let mut w = w.clone();
        (w.node_a, w.node_b, w.direction) = (a, b, Direction::PosY);
        let mut labels = crate::identity::LabelAllocator::new();
        for _ in 0..n {
            w.label = labels.allocate("W").unwrap_or_else(|e| panic!("{e}"));
        }
        doc.walls.insert(id, w);
    }
    id
}

#[test]
fn a_door_that_swings_into_a_perpendicular_wall_is_reported() {
    let (mut doc, d) = swing_door();
    let wall = crosswall(&mut doc, 2, 90, 10);
    assert_eq!(found(&doc), vec![clearance(d, wall)]);
    // Its face on the open leaf: touching.
    let (mut doc, _) = swing_door();
    crosswall(&mut doc, 2, 58, 2);
    assert_eq!(found(&doc), vec![]);
    // A demolished wall is not in the way.
    let (mut doc, _) = swing_door();
    let wall = crosswall(&mut doc, 2, 90, 10);
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.function = Function::Demolished;
    }
    assert_eq!(found(&doc), vec![]);
}

#[test]
fn two_doors_whose_arcs_cross_are_reported() {
    // Two doors at the corner of two walls, each swinging into the room.
    let two = |along: i64| {
        let mut doc = base();
        let a = door(&mut doc, 1, 10, hinged(HostEnd::NodeA, WallSide::Left, 90));
        let wall = crosswall(&mut doc, 2, 0, 0);
        let b = door_nm(
            &mut doc,
            2,
            wall,
            along * IN,
            36 * IN,
            Some(hinged(HostEnd::NodeA, WallSide::Right, 90)),
        );
        (doc, a, b)
    };
    let (doc, a, b) = two(10);
    assert_eq!(found(&doc), vec![clearance(a, b)]);
    let (doc, _, _) = two(50);
    assert_eq!(found(&doc), vec![]);
}

#[test]
fn arcs_that_only_touch_are_not_reported() {
    // Pivots 72 in apart, facing each other: the arcs meet at one point.
    let facing = |gap: i64| {
        let mut doc = base();
        let a = door(&mut doc, 1, 60, hinged(HostEnd::NodeA, WallSide::Left, 90));
        let b = door_nm(
            &mut doc,
            2,
            WALL,
            96 * IN - gap,
            36 * IN,
            Some(hinged(HostEnd::NodeB, WallSide::Left, 90)),
        );
        (doc, a, b)
    };
    let (doc, _, _) = facing(0);
    assert_eq!(found(&doc), vec![]);
    let (doc, a, b) = facing(2);
    assert_eq!(found(&doc), vec![clearance(a, b)]);
    // Opened flat, one leaf sweeps over its neighbor.
    let mut doc = base();
    let a = door(&mut doc, 1, 60, hinged(HostEnd::NodeB, WallSide::Left, 180));
    let b = door(
        &mut doc,
        2,
        100,
        hinged(HostEnd::NodeB, WallSide::Left, 135),
    );
    assert_eq!(found(&doc), vec![clearance(a, b)]);
}

fn barn_door(start: i64) -> (Document, Uuid) {
    let mut doc = base();
    let d = door(&mut doc, 1, start, barn(HostEnd::NodeB, WallSide::Left));
    (doc, d)
}

#[test]
fn a_barn_leaf_that_runs_into_a_corner_is_reported() {
    let slide = |d: Uuid| key(ViolationKind::BarnSlide, vec![d]);
    // 40 in of wall beyond the jamb is just enough.
    let (doc, _) = barn_door(164);
    assert_eq!(found(&doc), vec![]);
    let (mut doc, d) = barn_door(164);
    if let Some(o) = doc.openings.get_mut(&d) {
        o.start = len(164 * IN + 1);
    }
    assert_eq!(found(&doc), vec![slide(d)]);
    // A wall standing on the mount face is in the leaf's way.
    let (mut doc, d) = barn_door(60);
    let wall = crosswall(&mut doc, 2, 120, 2);
    assert_eq!(found(&doc), vec![clearance(d, wall)]);
}

#[test]
fn a_barn_leaf_reports_another_opening_on_its_slide_side() {
    let (mut doc, d) = barn_door(60);
    let other = door_nm(&mut doc, 2, WALL, 130 * IN, 20 * IN, None);
    assert_eq!(
        found(&doc),
        vec![key(ViolationKind::BarnSlide, vec![d, other])]
    );
    if let Some(o) = doc.openings.get_mut(&other) {
        o.start = len(136 * IN);
    }
    assert_eq!(found(&doc), vec![]);
}

#[test]
fn a_slid_barn_leaf_reports_a_footprint_it_meets() {
    let (mut doc, d) = barn_door(60);
    let thick = 2 * IN + 7 * IN / 4;
    let b = bench(&mut doc, 1, 100 * IN, 2 * IN + thick);
    assert_eq!(found(&doc), vec![]);
    set_center(&mut doc, b, 124 * IN, 2 * IN + thick + 12 * IN - 1);
    assert_eq!(found(&doc), vec![clearance(d, b)]);
}

/// The bench cut to 2 in high, so that it fits between the leaf and the rail,
/// with its underside `up` nm above the floor, against the mount face of
/// [`barn_door`], from x = `x` in.
fn shelf(doc: &mut Document, x: i64, up: i64) -> Uuid {
    let id = bench(doc, 1, x * IN, 2 * IN);
    small_box(doc, id);
    if let Some(t) = doc.element_types.get_mut(&uid(13, 1)) {
        t.declared_dimensions.height = len(2 * IN);
    }
    if let Some(Placement::Floor { elevation, .. }) =
        doc.occurrences.get_mut(&id).map(|o| &mut o.placement)
    {
        *elevation = sourced(up);
    }
    id
}

/// T-659: the door's head is 80 in up, the leaf's top 81 1/2 in and the rail
/// from 84 in to 85 1/2 in. The closed leaf is from x = 58 to 98 in, the slid
/// leaf from 96 to 136 in, and the leaf's way and the rail from 58 to 136 in.
#[test]
fn a_barn_zone_reaches_the_top_of_the_leaf_and_of_the_rail() {
    // Each case: where the item starts along the wall, its underside, and
    // whether it is met.
    let leaf_top = 81 * IN + IN / 2;
    let rail_top = 85 * IN + IN / 2;
    let cases = [
        // Just above the head, in the leaf's path.
        (100, 80 * IN, true),
        (100, leaf_top - 1, true),
        (100, leaf_top, false),
        // The same in front of the doorway, which the leaf passes (Q-416).
        (46, 0, true),
        (46, 80 * IN, true),
        (46, leaf_top - 1, true),
        (46, leaf_top, false),
        // At the rail: over the slid leaf, and over the doorway only.
        (100, 84 * IN, true),
        (40, 84 * IN, true),
        (40, rail_top - 1, true),
        // Just above the rail.
        (100, rail_top, false),
        (40, rail_top, false),
    ];
    for (x, up, met) in cases {
        let (mut doc, d) = barn_door(60);
        let b = shelf(&mut doc, x, up);
        let want = if met { vec![clearance(d, b)] } else { vec![] };
        assert_eq!(found(&doc), want, "from x = {x} in, {up} nm up");
    }
}

/// The leaf's way reaches its standoff and thickness from the mount face in
/// front of the doorway too: touching there is not meeting.
#[test]
fn an_item_before_a_barn_doorway_is_met_within_the_leafs_depth() {
    let (mut doc, d) = barn_door(60);
    let face = 2 * IN + 2 * IN + 7 * IN / 4;
    let b = bench(&mut doc, 1, 46 * IN, face);
    assert_eq!(found(&doc), vec![]);
    set_center(&mut doc, b, 70 * IN, face + 12 * IN - 1);
    assert_eq!(found(&doc), vec![clearance(d, b)]);
}

#[test]
fn a_garage_strip_reports_ceiling_items_and_fixed_items_its_panels_reach() {
    let base_doc = || {
        let mut doc = base();
        let d = door_nm(
            &mut doc,
            1,
            WALL,
            60 * IN,
            96 * IN,
            Some(garage(WallSide::Left)),
        );
        (doc, d)
    };
    let hung = |doc: &mut Document| {
        let id = bench(doc, 1, 80 * IN, 20 * IN);
        if let Some(o) = doc.occurrences.get_mut(&id) {
            o.placement = Placement::CeilingMounted {
                x: sourced(104 * IN),
                y: sourced(32 * IN),
                rotation: Default::default(),
            };
        }
        id
    };
    // Its bottom is 78 in above the floor, below the head plus 12 in.
    let (mut doc, d) = base_doc();
    let low = hung(&mut doc);
    assert_eq!(found(&doc), vec![clearance(d, low)]);
    // Beside the strip: touching.
    set_center(&mut doc, low, 180 * IN, 32 * IN);
    assert_eq!(found(&doc), vec![]);
    // Above the panels.
    let (mut doc, _) = base_doc();
    let high = hung(&mut doc);
    small_box(&mut doc, high);
    assert_eq!(found(&doc), vec![]);
    // A floor item at panel height counts only when Fixed.
    let (mut doc, d) = base_doc();
    let beam = bench(&mut doc, 1, 80 * IN, 20 * IN);
    if let Some(Placement::Floor { elevation, .. }) =
        doc.occurrences.get_mut(&beam).map(|o| &mut o.placement)
    {
        *elevation = sourced(70 * IN);
    }
    assert_eq!(found(&doc), vec![]);
    if let Some(o) = doc.occurrences.get_mut(&beam) {
        o.fixed = true;
    }
    assert_eq!(found(&doc), vec![clearance(d, beam)]);
}

fn door_violations(doc: &Document) -> Vec<Violation> {
    validate(doc, MIN_JAMB_DISTANCE).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn door_violations_never_block_a_commit_and_cannot_be_pushed() -> Result<(), String> {
    let (mut doc, d) = swing_door();
    let b = bench(&mut doc, 1, 100 * IN, 10 * IN);
    let doc = derive(doc).map_err(|e| e.to_string())?.document;
    let mut h = History::new(doc);
    let shift = cmd(
        1,
        Action::MoveOccurrence(MoveOccurrence {
            occurrence: b,
            axis: Axis::X,
            motion: Motion::Delta {
                delta: len(-20 * IN),
                source: None,
            },
            edit: None,
            absorb: vec![],
        }),
    );
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![shift],
        },
    )
    .map_err(|e| e.to_string())?;
    let keys: Vec<ViolationKey> = p.violations.iter().map(|v| v.key.clone()).collect();
    assert_eq!(
        keys.iter().map(|k| k.kind).collect::<Vec<_>>(),
        vec![ViolationKind::DoorClearance]
    );
    assert!(!p.blocked());
    assert!(!blocks_commit(&p.violations));
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    assert_eq!(door_violations(h.document()).len(), 1);
    let request = ClearanceRequest {
        movable: vec![b],
        axis: Axis::X,
        violations: keys.clone(),
    };
    assert_eq!(
        clearance_resolve(&h, &request),
        Err(ClearanceError::NotResolvable(keys[0].clone()))
    );
    let _ = d;
    Ok(())
}

#[test]
fn list_violations_gives_the_door_its_description_as_a_label() -> Result<(), String> {
    let (mut doc, d) = swing_door();
    bench(&mut doc, 1, 60 * IN, 10 * IN);
    let listed = list_violations(&doc, None).map_err(|e| e.to_string())?;
    assert!(!listed.blocks_commit);
    let labels: Vec<(ViolationKind, Vec<Option<String>>)> = listed
        .items
        .iter()
        .filter_map(|i| match i {
            ViolationItem::Violation { kind, entities, .. } => Some((
                *kind,
                entities
                    .iter()
                    .filter(|e| e.id == d)
                    .map(|e| e.label.clone())
                    .collect(),
            )),
            ViolationItem::Conflict { .. } => None,
        })
        .collect();
    assert_eq!(
        labels,
        vec![(
            ViolationKind::DoorClearance,
            vec![Some(
                "the door in W-001 at 5'-0\" from node at (0'-0\", 0'-0\")".to_string()
            )]
        )]
    );
    Ok(())
}

#[test]
fn a_barn_violation_says_what_is_free_and_needed() -> Result<(), String> {
    let (doc, _) = barn_door(190);
    let listed = list_violations(&doc, None).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(&listed).map_err(|e| e.to_string())?;
    assert!(
        text.contains(r#"{"free":"1'-2\"","needed":"3'-4\"","problem":"slide_too_short"}"#),
        "{text}"
    );
    Ok(())
}

/// The overlap checks of one `validate` once worked out every ceiling's
/// outline again for each hung item and again for each door.
#[test]
fn one_validate_works_out_each_ceiling_outline_once() {
    let mut doc = base();
    door(&mut doc, 1, 20, hinged(HostEnd::NodeA, WallSide::Left, 90));
    door(&mut doc, 2, 120, hinged(HostEnd::NodeA, WallSide::Left, 90));
    let square = vec![pt(0, 0), pt(240, 0), pt(240, 120), pt(0, 120)];
    doc.ceilings.insert(
        uid(21, 1),
        Ceiling {
            storey: STOREY,
            boundary: Boundary::Explicit { points: square },
            thickness: sourced(IN / 2),
            elevation: None,
            material: None,
        },
    );
    for n in 1..=3 {
        let at = i64::from(n) * 60 * IN;
        let hung = Placement::CeilingMounted {
            x: sourced(at),
            y: sourced(60 * IN),
            rotation: Default::default(),
        };
        put(&mut doc, n, hung, (i64::from(n) * 60, 60));
    }
    crate::mount::OUTLINES.set(0);
    found(&doc);
    assert_eq!(crate::mount::OUTLINES.get(), 1);
}
