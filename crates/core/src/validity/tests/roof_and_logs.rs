//! Roof-following walls, moved walls and acknowledgement.

use super::*;

/// DEC-6: a wall that follows a roof must lie inside the roof's footprint
/// plus overhangs, and name a roof that exists.
#[test]
fn roof_following_walls_must_lie_under_their_roof() {
    let roof = uid(15, 0);
    let mut doc = room();
    let pts = |v: &[(i64, i64)]| {
        v.iter()
            .map(|&(x, y)| Point {
                x: len(x * IN),
                y: len(y * IN),
            })
            .collect()
    };
    doc.roofs.insert(
        roof,
        Roof {
            storey: STOREY,
            // Over the room's exterior faces, -2 to 242 by -2 to 146 in.
            footprint: Boundary::Explicit {
                points: pts(&[(-2, -2), (242, -2), (242, 146), (-2, 146)]),
            },
            slope_direction: Sourced {
                value: Direction::PosY,
                source: Source::UserStated,
            },
            high_edge_height: sourced(110 * IN),
            low_edge_height: Some(sourced(100 * IN)),
            pitch: None,
            ledger: None,
            overhang: Overhang {
                pos_x: sourced(0),
                neg_x: sourced(0),
                pos_y: sourced(0),
                neg_y: sourced(0),
            },
            thickness: sourced(6 * IN),
            fascia_depth: sourced(6 * IN),
            material_slots: Default::default(),
        },
    );
    for w in doc.walls.values_mut() {
        w.top = WallTop::Roof { roof };
    }
    assert_eq!(check(&doc), vec![]);
    // Shrink the roof by 1 in on the east: the east wall sticks out.
    if let Some(r) = doc.roofs.get_mut(&roof) {
        r.footprint = Boundary::Explicit {
            points: pts(&[(-2, -2), (241, -2), (241, 146), (-2, 146)]),
        };
    }
    let v = check(&doc);
    assert_eq!(
        keys(&v),
        vec![
            (ViolationKind::WallTop, vec![wall_id(1)]),
            (ViolationKind::WallTop, vec![wall_id(2)]),
            (ViolationKind::WallTop, vec![wall_id(3)]),
        ]
    );
    assert_eq!(
        v.first().map(|v| v.detail.clone()),
        Some(Detail::WallTop(WallTopProblem::OutsideRoof))
    );
    // A 1 in overhang on the east covers it again.
    if let Some(r) = doc.roofs.get_mut(&roof) {
        r.overhang.pos_x = sourced(IN);
    }
    assert_eq!(check(&doc), vec![]);
    // A wall naming no roof.
    if let Some(w) = doc.walls.get_mut(&wall_id(4)) {
        w.top = WallTop::Roof { roof: uid(15, 9) };
    }
    let v = check(&doc);
    assert_eq!(keys(&v), vec![(ViolationKind::WallTop, vec![wall_id(4)])]);
    assert_eq!(
        v.first().map(|v| v.detail.clone()),
        Some(Detail::WallTop(WallTopProblem::UnknownRoof))
    );
}

/// 7.7: the checks are the only guard against a move that carries a wall
/// through another. Move the room's north wall onto, then past, the south wall.
#[test]
fn a_wall_moved_through_another_is_caught() {
    // Onto it: north wall now lies on the south wall; east and west have no length.
    let mut doc = room();
    move_node(&mut doc, 3, 240, 0);
    move_node(&mut doc, 4, 0, 0);
    let k = keys(&check(&doc));
    assert!(
        k.contains(&(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(3)])),
        "{k:?}"
    );
    assert!(
        k.contains(&(ViolationKind::WallLength, vec![wall_id(2)])),
        "{k:?}"
    );
    assert!(
        k.contains(&(ViolationKind::WallLength, vec![wall_id(4)])),
        "{k:?}"
    );
    // Through and past it: no overlap any more, but east and west now run backwards.
    let mut doc = room();
    move_node(&mut doc, 3, 240, -50);
    move_node(&mut doc, 4, 0, -50);
    let k = keys(&check(&doc));
    assert!(
        k.contains(&(ViolationKind::WallLength, vec![wall_id(2)])),
        "{k:?}"
    );
    assert!(
        k.contains(&(ViolationKind::WallLength, vec![wall_id(4)])),
        "{k:?}"
    );
    // A free wall slid sideways through a parallel one.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 100, 0);
    node(&mut doc, 3, 0, 10);
    node(&mut doc, 4, 100, 10);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosX);
    assert_eq!(check(&doc), vec![]);
    move_node(&mut doc, 3, 0, 1);
    move_node(&mut doc, 4, 100, 1);
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
    );
}

#[test]
fn acknowledged_violations_do_not_block() {
    let mut doc = room();
    doc.walls.remove(&wall_id(3));
    let v = check(&doc);
    assert!(blocks_commit(&v));
    for violation in &v {
        doc.acknowledged.insert(violation.key.clone());
    }
    let v = check(&doc);
    assert!(v.iter().all(|v| v.acknowledged));
    assert!(!blocks_commit(&v));
    // Fixing the problem and pruning drops the stale marks.
    let fixed = room();
    let mut doc_fixed = fixed.clone();
    doc_fixed.acknowledged = doc.acknowledged.clone();
    let v = check(&doc_fixed);
    assert_eq!(v, vec![]);
    prune_acknowledged(&mut doc_fixed, &v);
    assert!(doc_fixed.acknowledged.is_empty());
}

#[test]
fn violations_are_sorted_and_deterministic() {
    let mut doc = room();
    doc.walls.remove(&wall_id(3));
    move_node(&mut doc, 2, -10, 0);
    let a = check(&doc);
    let b = check(&doc.clone());
    assert_eq!(a, b);
    let ks: Vec<_> = a.iter().map(|v| v.key.clone()).collect();
    let mut sorted = ks.clone();
    sorted.sort();
    assert_eq!(ks, sorted);
}
